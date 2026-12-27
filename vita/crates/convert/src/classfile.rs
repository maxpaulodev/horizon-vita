//! Reads along in the game's own code, for the little that is in no file: the order of its lists, and how hard its
//! blocks are.
use horizon_assets::zip::Zip;
use std::collections::HashMap;

type Res<T> = Result<T, String>;

#[derive(Clone, Debug)]
enum Constant {
    None,
    Utf8(String),
    Int,
    Float(f32),
    Class(u16),
    Text,
    Member(u16, u16),
    Names(u16, u16),
}
struct Class {
    pool: Vec<Constant>,
    /// Code and count of local variables, by name and descriptor.
    methods: HashMap<(String, String), (Vec<u8>, usize)>,
    fields: Vec<String>,
}
struct Bytes<'a>(&'a [u8]);
impl<'a> Bytes<'a> {
    fn take(&mut self, n: usize) -> Res<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n).ok_or("a class file is cut short")?;
        self.0 = b;
        Ok(a)
    }
    fn u8(&mut self) -> Res<u8> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Res<u16> {
        Ok(u16::from_be_bytes(self.take(2)?.try_into().unwrap()))
    }
    fn u32(&mut self) -> Res<u32> {
        Ok(u32::from_be_bytes(self.take(4)?.try_into().unwrap()))
    }
}

impl Class {
    fn parse(bytes: &[u8]) -> Res<Self> {
        let mut b = Bytes(bytes);
        if b.u32()? != 0xcafe_babe {
            return Err("not a class file".into());
        }
        b.u32()?;
        let count = b.u16()? as usize;
        let mut pool = vec![Constant::None];
        while pool.len() < count {
            let tag = b.u8()?;
            let made = match tag {
                1 => {
                    let n = b.u16()? as usize;
                    Constant::Utf8(String::from_utf8_lossy(b.take(n)?).into_owned())
                }
                3 => {
                    b.u32()?;
                    Constant::Int
                }
                4 => Constant::Float(f32::from_bits(b.u32()?)),
                5 | 6 => {
                    // Longs and doubles take two places.
                    b.take(8)?;
                    pool.push(Constant::None);
                    Constant::None
                }
                7 => Constant::Class(b.u16()?),
                8 => {
                    b.u16()?;
                    Constant::Text
                }
                9..=11 => Constant::Member(b.u16()?, b.u16()?),
                12 => Constant::Names(b.u16()?, b.u16()?),
                15 => {
                    b.take(3)?;
                    Constant::None
                }
                16 | 19 | 20 => {
                    b.take(2)?;
                    Constant::None
                }
                17 | 18 => {
                    b.take(4)?;
                    Constant::None
                }
                _ => return Err(format!("unknown constant {tag}")),
            };
            pool.push(made);
        }
        let mut class = Class { pool, methods: HashMap::new(), fields: Vec::new() };
        b.take(6)?;
        let interfaces = b.u16()? as usize;
        b.take(interfaces * 2)?;
        for methods in [false, true] {
            for _ in 0..b.u16()? {
                b.u16()?;
                let (name, kind) = (class.utf8(b.u16()?)?, class.utf8(b.u16()?)?);
                if !methods {
                    class.fields.push(name.clone());
                }
                for _ in 0..b.u16()? {
                    let what = class.utf8(b.u16()?)?;
                    let n = b.u32()? as usize;
                    let body = b.take(n)?;
                    if methods && what == "Code" {
                        let mut c = Bytes(body);
                        c.u16()?;
                        let locals = c.u16()? as usize;
                        let n = c.u32()? as usize;
                        class.methods.insert((name.clone(), kind.clone()), (c.take(n)?.to_vec(), locals));
                    }
                }
            }
        }
        Ok(class)
    }
    fn utf8(&self, i: u16) -> Res<String> {
        match self.pool.get(i as usize) {
            Some(Constant::Utf8(s)) => Ok(s.clone()),
            _ => Err("bad name".into()),
        }
    }
    /// The class, name and descriptor of a field or method.
    fn member(&self, i: u16) -> Res<(String, String, String)> {
        let Some(Constant::Member(class, names)) = self.pool.get(i as usize) else { return Err("bad member".into()) };
        let (Some(Constant::Class(c)), Some(Constant::Names(n, d))) = (self.pool.get(*class as usize), self.pool.get(*names as usize)) else { return Err("bad member".into()) };
        Ok((self.utf8(*c)?, self.utf8(*n)?, self.utf8(*d)?))
    }
}

/// The names of a class's fields, in the order they were written.
pub fn fields(jar: &Zip, class: &str) -> Vec<String> {
    jar.read(&format!("{class}.class")).ok().and_then(|b| Class::parse(&b).ok()).map_or(Vec::new(), |c| c.fields)
}

/// What matters of an instruction to someone who only reads along.
pub enum Step {
    Float(f32),
    /// Class and field.
    Get(String, String),
    Put(String),
    /// Class, method and descriptor.
    Call(String, String, String),
}
/// The code of each method of a class, read from top to bottom.
pub fn steps(jar: &Zip, class: &str) -> Res<HashMap<(String, String), Vec<Step>>> {
    let c = Class::parse(&jar.read(&format!("{class}.class")).map_err(|e| format!("{class}: {e}"))?)?;
    let mut out = HashMap::new();
    for (key, (code, _)) in &c.methods {
        let (mut at, mut list) = (0, Vec::new());
        while at < code.len() {
            let op = code[at];
            let short = |i: usize| -> Res<u16> { Ok(u16::from_be_bytes([*code.get(at + i).ok_or("cut short")?, *code.get(at + i + 1).ok_or("cut short")?])) };
            let word = |i: usize| -> Res<i32> { Ok(((short(i)? as u32) << 16 | short(i + 2)? as u32) as i32) };
            let long = match op {
                0x0b..=0x0d => {
                    list.push(Step::Float((op - 0x0b) as f32));
                    1
                }
                0x12 | 0x13 => {
                    let i = if op == 0x12 { *code.get(at + 1).ok_or("cut short")? as u16 } else { short(1)? };
                    if let Some(Constant::Float(v)) = c.pool.get(i as usize) {
                        list.push(Step::Float(*v));
                    }
                    2 + (op == 0x13) as usize
                }
                0xb2 => {
                    let m = c.member(short(1)?)?;
                    list.push(Step::Get(m.0, m.1));
                    3
                }
                0xb3 => {
                    list.push(Step::Put(c.member(short(1)?)?.1));
                    3
                }
                0xb6..=0xb9 => {
                    let m = c.member(short(1)?)?;
                    list.push(Step::Call(m.0, m.1, m.2));
                    if op == 0xb9 { 5 } else { 3 }
                }
                0xaa | 0xab => {
                    let from = 4 - at % 4;
                    if op == 0xaa { from + 12 + 4 * (word(from + 8)? - word(from + 4)? + 1).max(0) as usize } else { from + 8 + 8 * word(from + 4)?.max(0) as usize }
                }
                0xc4 => if code.get(at + 1) == Some(&0x84) { 6 } else { 4 },
                0x10 | 0x15..=0x19 | 0x36..=0x3a | 0xa9 | 0xbc => 2,
                0x11 | 0x14 | 0x84 | 0x99..=0xa8 | 0xb4 | 0xb5 | 0xbb | 0xbd | 0xc0 | 0xc1 | 0xc6 | 0xc7 => 3,
                0xc5 => 4,
                0xba | 0xc8 | 0xc9 => 5,
                _ => 1,
            };
            at += long;
        }
        out.insert(key.clone(), list);
    }
    Ok(out)
}
