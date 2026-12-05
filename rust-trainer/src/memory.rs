use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::time::Duration;
use thiserror::Error;
use windows_sys::Win32::Foundation::{
    CloseHandle, BOOL, ERROR_BAD_LENGTH, ERROR_INVALID_ADDRESS, ERROR_NOACCESS,
    ERROR_PARTIAL_COPY, FILETIME, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM,
    WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Module32FirstW, Process32FirstW, Process32NextW, MODULEENTRY32W,
    PROCESSENTRY32W, TH32CS_SNAPMODULE, TH32CS_SNAPMODULE32, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    GetExitCodeProcess, GetProcessTimes, OpenProcess, WaitForSingleObject,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_VM_OPERATION,
    PROCESS_VM_READ, PROCESS_VM_WRITE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowThreadProcessId, IsWindowVisible,
};

const STILL_ACTIVE_CODE: u32 = 259;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameProcessIdentity {
    pub pid: u32,
    pub started_filetime: u64,
}

#[derive(Debug, Error)]
pub enum TrainerError {
    #[error("Game process is not running.")]
    Unavailable,
    #[error("{0}")]
    Transition(String),
    #[error("{0}")]
    Fatal(String),
}

pub type TrainerResult<T> = Result<T, TrainerError>;

pub struct Memory {
    handle: HANDLE,
    pub pid: u32,
    pub base: usize,
    pub size: usize,
    pub identity: GameProcessIdentity,
}

// HANDLE is an opaque Win32 kernel handle safe to send across threads when owned by a single Memory instance.
unsafe impl Send for Memory {}
unsafe impl Sync for Memory {}

impl Drop for Memory {
    fn drop(&mut self) {
        if self.handle != 0 && self.handle != INVALID_HANDLE_VALUE {
            unsafe {
                CloseHandle(self.handle);
            }
            self.handle = 0;
        }
    }
}

fn wide_to_string(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn filetime_to_u64(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | (ft.dwLowDateTime as u64)
}

pub fn find_processes_by_name(exe_name: &str) -> TrainerResult<Vec<u32>> {
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE || snapshot == 0 {
        let err = unsafe { GetLastError() };
        return Err(TrainerError::Fatal(format!(
            "Failed to enumerate processes (Win32 error {err})."
        )));
    }

    struct SnapshotGuard(HANDLE);
    impl Drop for SnapshotGuard {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
    let _guard = SnapshotGuard(snapshot);

    let mut entry: PROCESSENTRY32W = unsafe { zeroed() };
    entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;

    let mut matches = Vec::new();
    let mut ok = unsafe { Process32FirstW(snapshot, &mut entry) };
    while ok != 0 {
        let name = wide_to_string(&entry.szExeFile);
        if name.eq_ignore_ascii_case(exe_name) {
            matches.push(entry.th32ProcessID);
        }
        ok = unsafe { Process32NextW(snapshot, &mut entry) };
    }

    Ok(matches)
}

pub fn any_game_running() -> bool {
    for exe in ["HalfSwordUE5-Win64-Shipping.exe", "HalfSwordUE5.exe"] {
        if let Ok(pids) = find_processes_by_name(exe) {
            if !pids.is_empty() {
                return true;
            }
        }
    }
    false
}

impl Memory {
    pub fn open(writable: bool) -> TrainerResult<Self> {
        let matches = find_processes_by_name("HalfSwordUE5-Win64-Shipping.exe")?;
        if matches.is_empty() {
            return Err(TrainerError::Unavailable);
        }
        if matches.len() != 1 {
            return Err(TrainerError::Fatal(format!(
                "Expected one running Half Sword game; found {}.",
                matches.len()
            )));
        }

        let pid = matches[0];
        let mut access = PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ;
        if writable {
            access |= PROCESS_VM_WRITE | PROCESS_VM_OPERATION;
        }

        let handle = unsafe { OpenProcess(access, 0, pid) };
        if handle == 0 || handle == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            if find_processes_by_name("HalfSwordUE5-Win64-Shipping.exe")?.is_empty() {
                return Err(TrainerError::Unavailable);
            }
            return Err(TrainerError::Fatal(format!(
                "Cannot open game (Win32 error {err}). Run at the same elevation as the game."
            )));
        }

        let mut memory = Self {
            handle,
            pid,
            base: 0,
            size: 0,
            identity: GameProcessIdentity {
                pid,
                started_filetime: 0,
            },
        };

        if memory.has_exited() {
            return Err(TrainerError::Unavailable);
        }

        let mut creation: FILETIME = unsafe { zeroed() };
        let mut exit_ft: FILETIME = unsafe { zeroed() };
        let mut kernel_ft: FILETIME = unsafe { zeroed() };
        let mut user_ft: FILETIME = unsafe { zeroed() };
        if unsafe {
            GetProcessTimes(
                memory.handle,
                &mut creation,
                &mut exit_ft,
                &mut kernel_ft,
                &mut user_ft,
            )
        } == 0
        {
            if memory.has_exited() {
                return Err(TrainerError::Unavailable);
            }
            let err = unsafe { GetLastError() };
            return Err(TrainerError::Fatal(format!(
                "Cannot query game start time (Win32 error {err})."
            )));
        }
        memory.identity.started_filetime = filetime_to_u64(creation);

        let mod_snap =
            unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPMODULE | TH32CS_SNAPMODULE32, pid) };
        if mod_snap == INVALID_HANDLE_VALUE || mod_snap == 0 {
            let err = unsafe { GetLastError() };
            if memory.has_exited() {
                return Err(TrainerError::Unavailable);
            }
            if err == ERROR_BAD_LENGTH || err == ERROR_PARTIAL_COPY {
                return Err(TrainerError::Transition(
                    "Game module table is initializing.".into(),
                ));
            }
            return Err(TrainerError::Fatal(format!(
                "Cannot locate game module (Win32 error {err})."
            )));
        }

        struct ModGuard(HANDLE);
        impl Drop for ModGuard {
            fn drop(&mut self) {
                unsafe {
                    CloseHandle(self.0);
                }
            }
        }
        let _mod_guard = ModGuard(mod_snap);

        let mut module: MODULEENTRY32W = unsafe { zeroed() };
        module.dwSize = size_of::<MODULEENTRY32W>() as u32;
        if unsafe { Module32FirstW(mod_snap, &mut module) } == 0 {
            if memory.has_exited() {
                return Err(TrainerError::Unavailable);
            }
            return Err(TrainerError::Transition(
                "Game main module is not ready yet.".into(),
            ));
        }

        memory.base = module.modBaseAddr as usize;
        memory.size = module.modBaseSize as usize;
        if memory.base == 0 || memory.size == 0 {
            return Err(TrainerError::Fatal(
                "Cannot locate game module base address.".into(),
            ));
        }

        Ok(memory)
    }

    pub fn has_exited(&self) -> bool {
        if self.handle == 0 {
            return true;
        }
        let wait = unsafe { WaitForSingleObject(self.handle, 0) };
        if wait == WAIT_OBJECT_0 {
            return true;
        }
        let mut code: u32 = 0;
        if unsafe { GetExitCodeProcess(self.handle, &mut code) } != 0 {
            return code != STILL_ACTIVE_CODE;
        }
        false
    }

    pub fn uptime(&self) -> Duration {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        // Windows FILETIME epoch is 1601-01-01; Unix epoch is 11644473600s later.
        let unix_100ns = (now.as_nanos() / 100) as u64;
        let current_filetime = unix_100ns.saturating_add(116_444_736_000_000_000);
        let diff_100ns = current_filetime.saturating_sub(self.identity.started_filetime);
        Duration::from_nanos(diff_100ns.saturating_mul(100))
    }

    pub fn has_visible_window(&self) -> bool {
        struct Search {
            pid: u32,
            found: bool,
        }
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
            let state = &mut *(lparam as *mut Search);
            if IsWindowVisible(hwnd) != 0 {
                let mut window_pid: u32 = 0;
                GetWindowThreadProcessId(hwnd, &mut window_pid);
                if window_pid == state.pid {
                    state.found = true;
                    return 0;
                }
            }
            1
        }

        let mut search = Search {
            pid: self.pid,
            found: false,
        };
        unsafe {
            EnumWindows(Some(enum_proc), &mut search as *mut Search as LPARAM);
        }
        search.found
    }

    pub fn read_bytes(&self, address: usize, size: usize) -> TrainerResult<Vec<u8>> {
        if self.has_exited() {
            return Err(TrainerError::Unavailable);
        }
        let mut bytes = vec![0u8; size];
        let mut read: usize = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                address as *const c_void,
                bytes.as_mut_ptr() as *mut c_void,
                size,
                &mut read,
            )
        };
        if ok == 0 || read != size {
            let err = unsafe { GetLastError() };
            if self.has_exited() {
                return Err(TrainerError::Unavailable);
            }
            if matches!(
                err,
                ERROR_PARTIAL_COPY | ERROR_INVALID_ADDRESS | ERROR_NOACCESS
            ) {
                return Err(TrainerError::Transition(format!(
                    "Game memory changed while reading 0x{address:X}; waiting for loading."
                )));
            }
            return Err(TrainerError::Fatal(format!(
                "Cannot read 0x{address:X} ({size} bytes, Win32 error {err})."
            )));
        }
        Ok(bytes)
    }

    pub fn try_read_bytes(&self, address: usize, size: usize) -> TrainerResult<Option<Vec<u8>>> {
        if self.has_exited() {
            return Err(TrainerError::Unavailable);
        }
        if address <= 0x10000 {
            return Ok(None);
        }
        let mut bytes = vec![0u8; size];
        let mut read: usize = 0;
        let ok = unsafe {
            ReadProcessMemory(
                self.handle,
                address as *const c_void,
                bytes.as_mut_ptr() as *mut c_void,
                size,
                &mut read,
            )
        };
        if ok != 0 && read == size {
            Ok(Some(bytes))
        } else {
            Ok(None)
        }
    }

    pub fn read_val<T: Copy>(&self, address: usize) -> TrainerResult<T> {
        let bytes = self.read_bytes(address, size_of::<T>())?;
        Ok(unsafe { std::ptr::read_unaligned(bytes.as_ptr() as *const T) })
    }

    pub fn write_bytes(&self, address: usize, bytes: &[u8]) -> TrainerResult<()> {
        if self.has_exited() {
            return Err(TrainerError::Unavailable);
        }
        let mut written: usize = 0;
        let ok = unsafe {
            WriteProcessMemory(
                self.handle,
                address as *mut c_void,
                bytes.as_ptr() as *const c_void,
                bytes.len(),
                &mut written,
            )
        };
        if ok == 0 || written != bytes.len() {
            let err = unsafe { GetLastError() };
            if self.has_exited() {
                return Err(TrainerError::Unavailable);
            }
            if matches!(
                err,
                ERROR_PARTIAL_COPY | ERROR_INVALID_ADDRESS | ERROR_NOACCESS
            ) {
                return Err(TrainerError::Transition(format!(
                    "Game memory changed while writing 0x{address:X}; waiting for loading."
                )));
            }
            return Err(TrainerError::Fatal(format!(
                "Cannot write 0x{address:X} (Win32 error {err})."
            )));
        }
        Ok(())
    }

    pub fn sections(&self) -> TrainerResult<Vec<(String, usize, usize)>> {
        let pe_offset = self.read_val::<i32>(self.base + 0x3c)? as isize;
        if pe_offset <= 0 {
            return Err(TrainerError::Fatal("Invalid PE header offset.".into()));
        }
        let pe = (self.base as isize + pe_offset) as usize;
        let count = self.read_val::<u16>(pe + 6)? as usize;
        let optional_size = self.read_val::<u16>(pe + 20)? as usize;
        let mut section_addr = pe + 24 + optional_size;

        let mut sections = Vec::with_capacity(count);
        for _ in 0..count {
            let data = self.read_bytes(section_addr, 40)?;
            let raw_name = &data[0..8];
            let end = raw_name.iter().position(|&b| b == 0).unwrap_or(8);
            let name = String::from_utf8_lossy(&raw_name[..end]).into_owned();
            let virtual_size = u32::from_le_bytes(data[8..12].try_into().unwrap()) as usize;
            let virtual_addr = u32::from_le_bytes(data[12..16].try_into().unwrap()) as usize;
            sections.push((name, self.base + virtual_addr, virtual_size));
            section_addr += 40;
        }
        Ok(sections)
    }
}
