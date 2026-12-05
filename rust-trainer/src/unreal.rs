use crate::memory::{Memory, TrainerError, TrainerResult};
use std::collections::{HashMap, HashSet};
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct GameObject {
    pub address: usize,
    pub index: i32,
    pub name: String,
    pub class: usize,
    pub outer: usize,
    pub serial: i32,
}

#[derive(Debug, Clone)]
pub struct GameProperty {
    pub name: String,
    pub kind: String,
    pub offset: i32,
    pub size: i32,
    pub metadata: usize,
}

pub struct Unreal {
    pub memory: Memory,
    pub names: usize,
    pub objects: usize,
    name_cache: HashMap<i32, String>,
    property_cache: HashMap<usize, HashMap<String, GameProperty>>,
    ancestor_cache: HashMap<usize, HashSet<String>>,
}

impl Unreal {
    pub fn discover(memory: Memory, recovering_known_process: bool) -> TrainerResult<Self> {
        let sections = memory.sections()?;
        let data_sections: Vec<_> = sections.into_iter().filter(|s| s.0 == ".data").collect();
        if data_sections.len() != 1 {
            return Err(TrainerError::Fatal(
                "Unsupported game layout: expected single .data section.".into(),
            ));
        }
        let (_, section_addr, section_size) = data_sections[0];
        let data = memory.read_bytes(section_addr, section_size)?;

        let mut names = 0usize;
        let mut objects = 0usize;

        if data.len() >= 48 {
            let mut i = 16usize;
            while i < data.len() - 32 {
                let ptr_raw = i64::from_le_bytes(data[i..i + 8].try_into().unwrap());
                if (0x1_0000_0000..=0x7fff_ffff_ffff).contains(&ptr_raw) {
                    let ptr = ptr_raw as usize;

                    if names == 0
                        && (ptr & 0xffff) == 0
                        && (0..8192).contains(&i32::from_le_bytes(data[i - 8..i - 4].try_into().unwrap()))
                        && (1..0x20000)
                            .contains(&i32::from_le_bytes(data[i - 4..i].try_into().unwrap()))
                    {
                        if let Some(first) = memory.try_read_bytes(ptr, 8)? {
                            let header = u16::from_le_bytes([first[0], first[1]]);
                            if (header >> 6) == 4 && &first[2..6] == b"None" {
                                names = section_addr + i - 16;
                            }
                        }
                    }

                    let max = i32::from_le_bytes(data[i + 16..i + 20].try_into().unwrap());
                    let num = i32::from_le_bytes(data[i + 20..i + 24].try_into().unwrap());
                    let max_chunks = i32::from_le_bytes(data[i + 24..i + 28].try_into().unwrap());
                    let chunks = i32::from_le_bytes(data[i + 28..i + 32].try_into().unwrap());

                    if objects == 0
                        && (10_001..5_000_000).contains(&num)
                        && max >= num
                        && (1..1000).contains(&max_chunks)
                        && max == max_chunks * 65536
                        && chunks == (num + 65535) / 65536
                    {
                        if let Some(chunk) = memory.try_read_bytes(ptr, 8)? {
                            let chunk_ptr = i64::from_le_bytes(chunk[0..8].try_into().unwrap());
                            if chunk_ptr > 0 {
                                if let Some(item) = memory.try_read_bytes(chunk_ptr as usize, 24)? {
                                    let obj_ptr =
                                        i64::from_le_bytes(item[0..8].try_into().unwrap());
                                    if obj_ptr > 0 {
                                        if let Some(obj) =
                                            memory.try_read_bytes(obj_ptr as usize, 40)?
                                        {
                                            if i32::from_le_bytes(obj[12..16].try_into().unwrap())
                                                == 0
                                            {
                                                objects = section_addr + i;
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if names != 0 && objects != 0 {
                        break;
                    }
                }
                i += 8;
            }
        }

        if names == 0 || objects == 0 {
            if memory.has_exited() || !memory.has_visible_window() {
                return Err(TrainerError::Unavailable);
            }
            if recovering_known_process || memory.uptime() < Duration::from_secs(30) {
                return Err(TrainerError::Transition(
                    "Waiting for Unreal runtime data during startup, loading, or shutdown.".into(),
                ));
            }
            return Err(TrainerError::Fatal(
                "Unsupported game layout: Unreal name pool/object array could not be validated."
                    .into(),
            ));
        }

        let mut unreal = Self {
            memory,
            names,
            objects,
            name_cache: HashMap::new(),
            property_cache: HashMap::new(),
            ancestor_cache: HashMap::new(),
        };

        if unreal.name(0)? != "None" {
            return Err(TrainerError::Fatal(
                "Unreal name pool validation failed.".into(),
            ));
        }

        Ok(unreal)
    }

    pub fn name(&mut self, id: i32) -> TrainerResult<String> {
        if let Some(existing) = self.name_cache.get(&id) {
            return Ok(existing.clone());
        }
        let index = id as u32;
        if (index >> 16) >= 8192 {
            return Err(TrainerError::Fatal(format!(
                "Invalid Unreal name index {id}."
            )));
        }
        let block = self
            .memory
            .read_val::<i64>(self.names + 16 + ((index >> 16) as usize) * 8)?;
        if block <= 0 {
            return Err(TrainerError::Transition(
                "Unreal name block unavailable during loading.".into(),
            ));
        }
        let entry = (block as usize) + ((index & 65535) as usize) * 2;
        let header = self.memory.read_val::<u16>(entry)?;
        let length = (header >> 6) as usize;
        if length > 1023 {
            return Err(TrainerError::Fatal("Invalid Unreal name length.".into()));
        }
        let is_wide = (header & 1) != 0;
        let byte_len = length * if is_wide { 2 } else { 1 };
        let text = self.memory.read_bytes(entry + 2, byte_len)?;
        let result = if is_wide {
            let units: Vec<u16> = text
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16(&units)
                .map_err(|_| TrainerError::Fatal("Invalid UTF-16 Unreal name.".into()))?
        } else {
            String::from_utf8_lossy(&text).into_owned()
        };
        self.name_cache.insert(id, result.clone());
        Ok(result)
    }

    pub fn object_name(&mut self, address: usize) -> TrainerResult<String> {
        if address == 0 {
            return Ok("(null)".into());
        }
        let name_id = self.memory.read_val::<i32>(address + 0x18)?;
        self.name(name_id)
    }

    pub fn all_objects(&mut self, include_templates: bool) -> TrainerResult<Vec<GameObject>> {
        let count = self.memory.read_val::<i32>(self.objects + 20)?;
        if !(1..=5_000_000).contains(&count) {
            return Err(TrainerError::Fatal("Invalid Unreal object count.".into()));
        }
        let chunks = self.memory.read_val::<i64>(self.objects)? as usize;
        let mut results = Vec::with_capacity(count as usize);

        let mut start = 0i32;
        while start < count {
            let chunk = self
                .memory
                .read_val::<i64>(chunks + ((start / 65536) as usize) * 8)? as usize;
            let batch = (count - start).min(65536) as usize;
            let entries = self.memory.read_bytes(chunk, batch * 24)?;
            let mask = if include_templates { 0x18000 } else { 0x18030 };

            for (idx, entry) in entries.chunks_exact(24).enumerate() {
                let address_raw = i64::from_le_bytes(entry[0..8].try_into().unwrap());
                if address_raw <= 0 {
                    continue;
                }
                let address = address_raw as usize;
                let Some(obj) = self.memory.try_read_bytes(address, 40)? else {
                    continue;
                };
                let expected_index = start + idx as i32;
                if i32::from_le_bytes(obj[12..16].try_into().unwrap()) != expected_index {
                    continue;
                }
                let flags = u32::from_le_bytes(obj[8..12].try_into().unwrap());
                if (flags & mask) != 0 {
                    continue;
                }
                let name_id = i32::from_le_bytes(obj[24..28].try_into().unwrap());
                let class = i64::from_le_bytes(obj[16..24].try_into().unwrap()) as usize;
                let outer = i64::from_le_bytes(obj[32..40].try_into().unwrap()) as usize;
                let serial = i32::from_le_bytes(entry[16..20].try_into().unwrap());
                results.push(GameObject {
                    address,
                    index: expected_index,
                    name: self.name(name_id)?,
                    class,
                    outer,
                    serial,
                });
            }
            start += 65536;
        }
        Ok(results)
    }

    pub fn reference(&mut self, address: usize) -> TrainerResult<GameObject> {
        let obj = self.memory.read_bytes(address, 40)?;
        let index = i32::from_le_bytes(obj[12..16].try_into().unwrap());
        let item = self.item(index)?;
        let name_id = i32::from_le_bytes(obj[24..28].try_into().unwrap());
        let result = GameObject {
            address,
            index,
            name: self.name(name_id)?,
            class: i64::from_le_bytes(obj[16..24].try_into().unwrap()) as usize,
            outer: i64::from_le_bytes(obj[32..40].try_into().unwrap()) as usize,
            serial: i32::from_le_bytes(item[16..20].try_into().unwrap()),
        };
        self.ensure_live(&result)?;
        Ok(result)
    }

    fn item(&self, index: i32) -> TrainerResult<Vec<u8>> {
        let count = self.memory.read_val::<i32>(self.objects + 20)?;
        if index < 0 || index >= count {
            return Err(TrainerError::Transition("Object no longer exists.".into()));
        }
        let chunks = self.memory.read_val::<i64>(self.objects)? as usize;
        let chunk = self
            .memory
            .read_val::<i64>(chunks + ((index / 65536) as usize) * 8)? as usize;
        self.memory
            .read_bytes(chunk + ((index % 65536) as usize) * 24, 24)
    }

    pub fn ensure_live(&self, obj: &GameObject) -> TrainerResult<()> {
        let item = self.item(obj.index)?;
        let header = self.memory.read_bytes(obj.address, 40)?;
        let item_addr = i64::from_le_bytes(item[0..8].try_into().unwrap()) as usize;
        let item_serial = i32::from_le_bytes(item[16..20].try_into().unwrap());
        let item_flags = u32::from_le_bytes(item[8..12].try_into().unwrap());
        let header_index = i32::from_le_bytes(header[12..16].try_into().unwrap());
        let header_class = i64::from_le_bytes(header[16..24].try_into().unwrap()) as usize;
        let header_flags = u32::from_le_bytes(header[8..12].try_into().unwrap());

        if item_addr != obj.address
            || item_serial != obj.serial
            || header_index != obj.index
            || header_class != obj.class
            || (header_flags & 0x18030) != 0
            || (item_flags & 0x3020_0000) != 0
        {
            return Err(TrainerError::Transition(
                "Game objects changed or are being destroyed. Waiting for the new scene.".into(),
            ));
        }
        Ok(())
    }

    pub fn is_a(&mut self, obj: &GameObject, class_name: &str) -> TrainerResult<bool> {
        if let Some(classes) = self.ancestor_cache.get(&obj.class) {
            return Ok(classes.contains(class_name));
        }
        let mut classes = HashSet::new();
        let mut cur = obj.class;
        let mut seen = HashSet::new();
        while cur != 0 && seen.insert(cur) {
            classes.insert(self.object_name(cur)?);
            cur = self.memory.read_val::<i64>(cur + 0x40)? as usize;
        }
        let contains = classes.contains(class_name);
        self.ancestor_cache.insert(obj.class, classes);
        Ok(contains)
    }

    pub fn properties(&mut self, mut type_addr: usize) -> TrainerResult<Vec<GameProperty>> {
        let mut result = Vec::new();
        let mut visited = HashSet::new();
        while type_addr != 0 && visited.insert(type_addr) {
            let mut field = self.memory.read_val::<i64>(type_addr + 0x50)? as usize;
            let mut fields = HashSet::new();
            while field != 0 && fields.insert(field) {
                let bytes = self.memory.read_bytes(field, 0x78)?;
                let name_id = i32::from_le_bytes(bytes[0x20..0x24].try_into().unwrap());
                let name = self.name(name_id)?;
                let field_class = i64::from_le_bytes(bytes[8..16].try_into().unwrap()) as usize;
                let kind_id = self.memory.read_val::<i32>(field_class)?;
                let kind = self.name(kind_id)?;
                let offset = i32::from_le_bytes(bytes[0x44..0x48].try_into().unwrap());
                let size = i32::from_le_bytes(bytes[0x34..0x38].try_into().unwrap());
                result.push(GameProperty {
                    name,
                    kind,
                    offset,
                    size,
                    metadata: field,
                });
                field = i64::from_le_bytes(bytes[0x18..0x20].try_into().unwrap()) as usize;
            }
            type_addr = self.memory.read_val::<i64>(type_addr + 0x40)? as usize;
        }
        Ok(result)
    }

    fn ensure_class_properties(&mut self, class_addr: usize) -> TrainerResult<()> {
        if self.property_cache.contains_key(&class_addr) {
            return Ok(());
        }
        let mut map = HashMap::new();
        for p in self.properties(class_addr)? {
            map.entry(p.name.clone()).or_insert(p);
        }
        self.property_cache.insert(class_addr, map);
        Ok(())
    }

    pub fn try_property(
        &mut self,
        obj: &GameObject,
        name: &str,
        kind: &str,
    ) -> TrainerResult<Option<GameProperty>> {
        self.ensure_class_properties(obj.class)?;
        let class_size = self.memory.read_val::<i32>(obj.class + 0x58)?;
        let Some(prop) = self
            .property_cache
            .get(&obj.class)
            .and_then(|m| m.get(name))
            .cloned()
        else {
            return Ok(None);
        };
        if prop.kind != kind || prop.offset < 0x28 || prop.offset + prop.size > class_size {
            return Ok(None);
        }
        Ok(Some(prop))
    }

    pub fn property(
        &mut self,
        obj: &GameObject,
        name: &str,
        kind: &str,
    ) -> TrainerResult<GameProperty> {
        if let Some(prop) = self.try_property(obj, name, kind)? {
            return Ok(prop);
        }
        let class_name = self.object_name(obj.class)?;
        Err(TrainerError::Fatal(format!(
            "Unsupported build: {class_name}.{name} is not a valid {kind}."
        )))
    }

    pub fn boolean_property(
        &mut self,
        obj: &GameObject,
        name: &str,
    ) -> TrainerResult<GameProperty> {
        let p = self.property(obj, name, "BoolProperty")?;
        let layout = self.memory.read_bytes(p.metadata + 0x70, 4)?;
        if p.size != 1 || layout[1] != 0 || layout[2] != 1 || layout[3] != 255 {
            return Err(TrainerError::Fatal(format!(
                "Unsupported {name} boolean layout."
            )));
        }
        Ok(p)
    }

    pub fn try_boolean_property(
        &mut self,
        obj: &GameObject,
        name: &str,
    ) -> TrainerResult<Option<GameProperty>> {
        let Some(p) = self.try_property(obj, name, "BoolProperty")? else {
            return Ok(None);
        };
        let layout = self.memory.read_bytes(p.metadata + 0x70, 4)?;
        if p.size != 1 || layout[1] != 0 || layout[2] != 1 || layout[3] != 255 {
            return Ok(None);
        }
        Ok(Some(p))
    }
}
