//! Valve's binary KeyValues, the on-disk format of `shortcuts.vdf`.
//!
//! Unlike the text VDF used by `localconfig.vdf` / `loginusers.vdf`, Steam
//! writes `shortcuts.vdf` in a compact binary layout: every node is a type
//! byte, then a NUL-terminated key, then the value. Objects end with `0x08`.
//!
//! The parser keeps everything it reads (key order, raw string bytes, value
//! types, and any bytes after the root terminator) so an unmodified document
//! serializes byte-identical to what Steam wrote.

const TYPE_OBJECT: u8 = 0x00;
const TYPE_STRING: u8 = 0x01;
const TYPE_INT: u8 = 0x02;
const TYPE_FLOAT: u8 = 0x03;
const TYPE_PTR: u8 = 0x04;
const TYPE_WSTRING: u8 = 0x05;
const TYPE_COLOR: u8 = 0x06;
const TYPE_UINT64: u8 = 0x07;
const TYPE_END: u8 = 0x08;
const TYPE_INT64: u8 = 0x0A;

/// A binary VDF value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    Obj(Vec<Entry>),
    /// Raw bytes (Steam writes UTF-8).
    Str(Vec<u8>),
    Int(i32),
    Float(u32),
    Ptr(u32),
    Color(u32),
    UInt64(u64),
    Int64(i64),
    WStr(Vec<u16>),
}

impl Node {
    pub(crate) fn string(value: &str) -> Node {
        Node::Str(value.as_bytes().to_vec())
    }

    pub(crate) fn as_str(&self) -> Option<String> {
        match self {
            Node::Str(bytes) => Some(String::from_utf8_lossy(bytes).into_owned()),
            _ => None,
        }
    }

    #[cfg(test)]
    pub(crate) fn as_obj(&self) -> Option<&Vec<Entry>> {
        match self {
            Node::Obj(entries) => Some(entries),
            _ => None,
        }
    }

    pub(crate) fn as_obj_mut(&mut self) -> Option<&mut Vec<Entry>> {
        match self {
            Node::Obj(entries) => Some(entries),
            _ => None,
        }
    }
}

/// One `key = value` pair inside an object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    pub(crate) key: Vec<u8>,
    pub(crate) value: Node,
}

impl Entry {
    pub(crate) fn new(key: &str, value: Node) -> Self {
        Entry {
            key: key.as_bytes().to_vec(),
            value,
        }
    }

    pub(crate) fn key_str(&self) -> String {
        String::from_utf8_lossy(&self.key).into_owned()
    }
}

/// A whole document: the root object plus enough context to re-write it
/// byte-identically when nothing changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Document {
    pub(crate) root: Vec<Entry>,
    /// Whether the root object ended with its `0x08` terminator.
    pub(crate) terminated: bool,
    /// Any bytes after the root terminator, kept verbatim.
    pub(crate) trailer: Vec<u8>,
}

impl Document {
    /// An empty `shortcuts` object (what to write for a brand-new file).
    pub(crate) fn empty_shortcuts() -> Self {
        Self {
            root: vec![Entry::new("shortcuts", Node::Obj(Vec::new()))],
            terminated: true,
            trailer: Vec::new(),
        }
    }

    /// Case-insensitive lookup of a top-level key.
    #[cfg(test)]
    pub(crate) fn get(&self, key: &str) -> Option<&Node> {
        self.root
            .iter()
            .find(|entry| entry.key.eq_ignore_ascii_case(key.as_bytes()))
            .map(|entry| &entry.value)
    }

    pub(crate) fn get_mut(&mut self, key: &str) -> Option<&mut Node> {
        self.root
            .iter_mut()
            .find(|entry| entry.key.eq_ignore_ascii_case(key.as_bytes()))
            .map(|entry| &mut entry.value)
    }
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8, String> {
        let byte = *self
            .data
            .get(self.pos)
            .ok_or_else(|| format!("unexpected end of data at byte {}", self.pos))?;
        self.pos += 1;
        Ok(byte)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self
            .pos
            .checked_add(count)
            .filter(|end| *end <= self.data.len())
            .ok_or_else(|| format!("unexpected end of data at byte {}", self.pos))?;
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Ok(slice)
    }

    fn cstr(&mut self) -> Result<Vec<u8>, String> {
        let rest = &self.data[self.pos..];
        let nul = rest
            .iter()
            .position(|byte| *byte == 0)
            .ok_or_else(|| format!("unterminated string at byte {}", self.pos))?;
        let string = rest[..nul].to_vec();
        self.pos += nul + 1;
        Ok(string)
    }

    fn u32(&mut self) -> Result<u32, String> {
        let bytes: [u8; 4] = self
            .take(4)?
            .try_into()
            .map_err(|_| "expected 4 bytes".to_string())?;
        Ok(u32::from_le_bytes(bytes))
    }

    fn u64(&mut self) -> Result<u64, String> {
        let bytes: [u8; 8] = self
            .take(8)?
            .try_into()
            .map_err(|_| "expected 8 bytes".to_string())?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// Parses entries until the object terminator. `Ok(false)` when the data
    /// ends first (only accepted at the root, for truncated files).
    fn object(&mut self, out: &mut Vec<Entry>, depth: usize) -> Result<bool, String> {
        if depth > 64 {
            return Err("nesting too deep".to_string());
        }
        loop {
            if self.pos >= self.data.len() {
                return Ok(false);
            }
            let type_byte = self.byte()?;
            if type_byte == TYPE_END {
                return Ok(true);
            }
            let key = self.cstr()?;
            let value = match type_byte {
                TYPE_OBJECT => {
                    let mut children = Vec::new();
                    if !self.object(&mut children, depth + 1)? {
                        return Err(format!(
                            "unterminated object {:?}",
                            String::from_utf8_lossy(&key)
                        ));
                    }
                    Node::Obj(children)
                }
                TYPE_STRING => Node::Str(self.cstr()?),
                TYPE_INT => Node::Int(self.u32()? as i32),
                TYPE_FLOAT => Node::Float(self.u32()?),
                TYPE_PTR => Node::Ptr(self.u32()?),
                TYPE_COLOR => Node::Color(self.u32()?),
                TYPE_UINT64 => Node::UInt64(self.u64()?),
                TYPE_INT64 => Node::Int64(self.u64()? as i64),
                TYPE_WSTRING => {
                    let mut units = Vec::new();
                    loop {
                        let bytes = self.take(2)?;
                        let unit = u16::from_le_bytes([bytes[0], bytes[1]]);
                        if unit == 0 {
                            break;
                        }
                        units.push(unit);
                    }
                    Node::WStr(units)
                }
                other => {
                    return Err(format!(
                        "unknown value type 0x{other:02x} at byte {}",
                        self.pos - 1
                    ))
                }
            };
            out.push(Entry { key, value });
        }
    }
}

pub(crate) fn parse(data: &[u8]) -> Result<Document, String> {
    let mut reader = Reader { data, pos: 0 };
    let mut root = Vec::new();
    let terminated = reader.object(&mut root, 0)?;
    let trailer = data[reader.pos..].to_vec();
    Ok(Document {
        root,
        terminated,
        trailer,
    })
}

fn write_entries(out: &mut Vec<u8>, entries: &[Entry]) {
    for entry in entries {
        let type_byte = match &entry.value {
            Node::Obj(_) => TYPE_OBJECT,
            Node::Str(_) => TYPE_STRING,
            Node::Int(_) => TYPE_INT,
            Node::Float(_) => TYPE_FLOAT,
            Node::Ptr(_) => TYPE_PTR,
            Node::Color(_) => TYPE_COLOR,
            Node::UInt64(_) => TYPE_UINT64,
            Node::Int64(_) => TYPE_INT64,
            Node::WStr(_) => TYPE_WSTRING,
        };
        out.push(type_byte);
        out.extend_from_slice(&entry.key);
        out.push(0);
        match &entry.value {
            Node::Obj(children) => {
                write_entries(out, children);
                out.push(TYPE_END);
            }
            Node::Str(bytes) => {
                out.extend_from_slice(bytes);
                out.push(0);
            }
            Node::Int(value) => out.extend_from_slice(&(*value as u32).to_le_bytes()),
            Node::Float(value) | Node::Ptr(value) | Node::Color(value) => {
                out.extend_from_slice(&value.to_le_bytes())
            }
            Node::UInt64(value) => out.extend_from_slice(&value.to_le_bytes()),
            Node::Int64(value) => out.extend_from_slice(&value.to_le_bytes()),
            Node::WStr(units) => {
                for unit in units {
                    out.extend_from_slice(&unit.to_le_bytes());
                }
                out.extend_from_slice(&[0, 0]);
            }
        }
    }
}

/// Serializes a document (byte-identical to the input when nothing changed).
pub(crate) fn serialize(document: &Document) -> Vec<u8> {
    let mut out = Vec::new();
    write_entries(&mut out, &document.root);
    if document.terminated {
        out.push(TYPE_END);
    }
    out.extend_from_slice(&document.trailer);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A real `shortcuts.vdf` written by Steam (one "Control.exe" entry),
    /// pinned from Heroic's test fixtures. Its `appid` is a Steam-assigned id,
    /// so it must NOT be reinterpreted; it only needs to round-trip exactly.
    const REAL: &[u8] = b"\x00shortcuts\x00\x000\x00\x02appid\x00\xed\x0f\xae\x99\x01AppName\x00Control.exe\x00\x01Exe\x00\"/data/Games/Heroic/Control/Control.exe\"\x00\x01StartDir\x00/data/Games/Heroic/Control/\x00\x01icon\x00\x00\x01ShortcutPath\x00\x00\x01LaunchOptions\x00WINEDLLOVERRIDES=dxgi.dll=n,b %COMMAND%\x00\x02IsHidden\x00\x00\x00\x00\x00\x02AllowDesktopConfig\x00\x01\x00\x00\x00\x02AllowOverlay\x00\x01\x00\x00\x00\x02OpenVR\x00\x00\x00\x00\x00\x02Devkit\x00\x00\x00\x00\x00\x01DevkitGameID\x00\x00\x02DevkitOverrideAppID\x00\x00\x00\x00\x00\x02LastPlayTime\x00\x85m\xa3j\x01FlatpakAppID\x00\x00\x01sortas\x00\x00\x00tags\x00\x08\x08\x08\x08";

    #[test]
    fn real_steam_file_round_trips_byte_identical() {
        let document = parse(REAL).expect("parse real shortcuts.vdf");
        assert!(document.terminated);
        assert!(document.trailer.is_empty());

        let shortcuts = document.get("shortcuts").expect("shortcuts").as_obj().expect("object");
        assert_eq!(shortcuts.len(), 1);
        let fields = shortcuts[0].value.as_obj().expect("entry object");

        let app_name = fields
            .iter()
            .find(|entry| entry.key == b"AppName")
            .expect("AppName");
        assert_eq!(app_name.value.as_str().as_deref(), Some("Control.exe"));

        assert_eq!(serialize(&document), REAL);
    }

    #[test]
    fn empty_shortcuts_round_trips() {
        let document = Document::empty_shortcuts();
        let bytes = serialize(&document);
        assert_eq!(parse(&bytes).expect("parse"), document);
        // An empty shortcuts object: object, "shortcuts", NUL, END, END.
        assert_eq!(bytes, b"\x00shortcuts\x00\x08\x08");
    }

    #[test]
    fn all_supported_value_types_round_trip() {
        let document = Document {
            root: vec![Entry::new(
                "o",
                Node::Obj(vec![
                    Entry::new("s", Node::string("hello")),
                    Entry::new("i", Node::Int(-5)),
                    Entry::new("u", Node::UInt64(u64::MAX - 3)),
                    Entry::new("l", Node::Int64(-12345)),
                    Entry::new("e", Node::Obj(Vec::new())),
                ]),
            )],
            terminated: true,
            trailer: Vec::new(),
        };
        let bytes = serialize(&document);
        assert_eq!(parse(&bytes).expect("parse"), document);
    }

    #[test]
    fn truncated_root_and_trailer_are_preserved() {
        // Missing the final root terminator.
        let cut = &REAL[..REAL.len() - 1];
        let document = parse(cut).expect("parse truncated");
        assert!(!document.terminated);
        assert_eq!(serialize(&document), cut);

        // Extra bytes after the root terminator are kept as the trailer.
        let mut extra = REAL.to_vec();
        extra.extend_from_slice(b"\x08\x08");
        let document = parse(&extra).expect("parse with trailer");
        assert!(document.terminated);
        assert_eq!(document.trailer, b"\x08\x08");
        assert_eq!(serialize(&document), extra);
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        assert!(parse(b"\x00shortcuts\x00\x000\x00\x02appid\x00\x01").is_err());
        assert!(parse(b"\x09key\x00").is_err());
        assert!(parse(b"\x01key").is_err());
        assert!(parse(b"\x00a\x00\x00b\x00").is_err());
        assert!(parse(b"").expect("empty parses").root.is_empty());
    }
}
