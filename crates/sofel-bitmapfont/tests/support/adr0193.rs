//! BDF and PCF faces with chosen properties (root ADR 0193).
//!
//! The BDF faces are `order.bdf` with its properties replaced. The PCF
//! faces are `mono.pcf` with its properties table replaced and the
//! later tables moved.

const ORDER: &str = include_str!("../data/order.bdf");
const MONO: &[u8] = include_bytes!("../data/mono.pcf");

/// `order.bdf` with the property lines `lines` (and its `DEFAULT_CHAR`).
pub fn bdf(lines: &[&str]) -> Vec<u8> {
    let start = ORDER.find("STARTPROPERTIES").unwrap();
    let end = ORDER.find("ENDPROPERTIES").unwrap();
    let mut text = String::from(&ORDER[..start]);
    text.push_str(&format!("STARTPROPERTIES {}\n", lines.len() + 1));
    text.push_str("DEFAULT_CHAR 66\n");
    for line in lines {
        text.push_str(line);
        text.push('\n');
    }
    text.push_str(&ORDER[end..]);
    text.into_bytes()
}

/// One property of a built PCF table.
#[derive(Clone, Copy, Debug)]
pub enum PcfValue<'a> {
    /// A string property.
    Atom(&'a [u8]),
    /// An integer property.
    Integer(i32),
}

fn u32_at(data: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(data[at..at + 4].try_into().unwrap())
}

/// `mono.pcf` whose properties are `PIXEL_SIZE 8` followed by `props`,
/// stored most significant byte first.
pub fn pcf(props: &[(&[u8], PcfValue<'_>)]) -> Vec<u8> {
    let all: Vec<(&[u8], PcfValue<'_>)> =
        std::iter::once((&b"PIXEL_SIZE"[..], PcfValue::Integer(8)))
            .chain(props.iter().copied())
            .collect();
    let mut strings = Vec::new();
    let mut add = |bytes: &[u8]| {
        let at = strings.len() as u32;
        strings.extend_from_slice(bytes);
        strings.push(0);
        at
    };
    let mut table = Vec::new();
    table.extend_from_slice(&0x0eu32.to_le_bytes());
    table.extend_from_slice(&(all.len() as u32).to_be_bytes());
    for (name, value) in &all {
        let name = add(name);
        let (is_string, value) = match value {
            PcfValue::Atom(atom) => (1u8, add(atom)),
            PcfValue::Integer(value) => (0u8, value.cast_unsigned()),
        };
        table.extend_from_slice(&name.to_be_bytes());
        table.push(is_string);
        table.extend_from_slice(&value.to_be_bytes());
    }
    table.resize(table.len() + (4 - all.len() % 4) % 4, 0);
    table.extend_from_slice(&(strings.len() as u32).to_be_bytes());
    table.extend_from_slice(&strings);
    table.resize(table.len().next_multiple_of(4), 0);

    // FreeType reads the tables in file order and never seeks back, so the
    // new table takes the old one's place and the later tables move.
    let tables = u32_at(MONO, 4) as usize;
    let records: Vec<usize> = (0..tables).map(|i| 8 + 16 * i).collect();
    let old = *records.iter().find(|at| u32_at(MONO, **at) == 1).unwrap();
    let (old_size, old_offset) = (u32_at(MONO, old + 8), u32_at(MONO, old + 12));
    let grown = table.len() as u32;
    let mut data = MONO[..old_offset as usize].to_vec();
    data.extend_from_slice(&table);
    data.extend_from_slice(&MONO[(old_offset + old_size) as usize..]);
    for at in records {
        let offset = u32_at(MONO, at + 12);
        let (size, offset) = if at == old {
            (grown, offset)
        } else if offset > old_offset {
            (u32_at(MONO, at + 8), offset - old_size + grown)
        } else {
            (u32_at(MONO, at + 8), offset)
        };
        data[at + 8..at + 12].copy_from_slice(&size.to_le_bytes());
        data[at + 12..at + 16].copy_from_slice(&offset.to_le_bytes());
    }
    data
}
