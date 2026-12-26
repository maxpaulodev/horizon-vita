//! Reads mob models out of the game's own code. A model is no file: a static method builds it box by box. This runs
//! such a method, knowing only the few instructions and the builder classes these methods use; anything else is an
//! error, never a guess.
use horizon_assets::zip::Zip;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// A box in the game's model space: y down, the front toward -z, in 1/16 block.
#[derive(Clone, Debug, PartialEq)]
pub struct Cube {
    pub from: [f32; 3],
    pub size: [f32; 3],
    pub grow: [f32; 3],
    pub uv: [i32; 2],
    pub mirror: bool,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Part {
    pub name: String,
    pub parent: Option<usize>,
    /// Offset from the parent, then turns about x, y and z.
    pub pose: [f32; 6],
    pub cubes: Vec<Cube>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layer {
    /// Parents come before their children; the first is the root.
    pub parts: Vec<Part>,
    pub texture: [i32; 2],
}

enum Object {
    Raw,
    Mesh(Rc<RefCell<Vec<Part>>>),
    Part(Rc<RefCell<Vec<Part>>>, usize),
    Builder { cubes: Vec<Cube>, uv: [i32; 2], mirror: bool },
    Pose([f32; 6]),
    Grow([f32; 3]),
    Layer(Layer),
}
#[derive(Clone)]
enum Value {
    Null,
    Int(i32),
    Float(f32),
    Text(String),
    Ref(Rc<RefCell<Object>>),
}
type Res<T> = Result<T, String>;
impl Value {
    fn int(&self) -> Res<i32> {
        if let Value::Int(v) = self { Ok(*v) } else { Err("an int was expected".into()) }
    }
    fn float(&self) -> Res<f32> {
        if let Value::Float(v) = self { Ok(*v) } else { Err("a float was expected".into()) }
    }
    fn text(&self) -> Res<String> {
        if let Value::Text(v) = self { Ok(v.clone()) } else { Err("a string was expected".into()) }
    }
    fn object(&self) -> Res<Rc<RefCell<Object>>> {
        if let Value::Ref(v) = self { Ok(v.clone()) } else { Err("an object was expected".into()) }
    }
    fn pose(&self) -> Res<[f32; 6]> {
        if let Object::Pose(p) = &*self.object()?.borrow() { Ok(*p) } else { Err("a pose was expected".into()) }
    }
    fn grow(&self) -> Res<[f32; 3]> {
        if let Object::Grow(g) = &*self.object()?.borrow() { Ok(*g) } else { Err("a deformation was expected".into()) }
    }
}
fn new(o: Object) -> Value {
    Value::Ref(Rc::new(RefCell::new(o)))
}

#[derive(Clone, Debug)]
enum Constant {
    None,
    Utf8(String),
    Int(i32),
    Float(f32),
    Class(u16),
    Text(u16),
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
                3 => Constant::Int(b.u32()? as i32),
                4 => Constant::Float(f32::from_bits(b.u32()?)),
                5 | 6 => {
                    // Longs and doubles take two places.
                    b.take(8)?;
                    pool.push(Constant::None);
                    Constant::None
                }
                7 => Constant::Class(b.u16()?),
                8 => Constant::Text(b.u16()?),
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

/// The kinds of a descriptor's arguments, a letter each; `L` is any object.
fn arguments(descriptor: &str) -> Vec<char> {
    let mut out = Vec::new();
    let mut c = descriptor.trim_start_matches('(').chars();
    while let Some(k) = c.next() {
        match k {
            ')' => break,
            'L' => {
                out.push('L');
                c.find(|&c| c == ';');
            }
            k => out.push(k),
        }
    }
    out
}

pub struct Models<'a> {
    jar: &'a Zip,
    classes: HashMap<String, Rc<Class>>,
    steps: usize,
}
const BUILDERS: &str = "net/minecraft/client/model/geom/";

impl<'a> Models<'a> {
    pub fn new(jar: &'a Zip) -> Self {
        Self { jar, classes: HashMap::new(), steps: 0 }
    }
    fn class(&mut self, name: &str) -> Res<Rc<Class>> {
        if let Some(c) = self.classes.get(name) {
            return Ok(c.clone());
        }
        let bytes = self.jar.read(&format!("{name}.class")).map_err(|e| format!("{name}: {e}"))?;
        let c = Rc::new(Class::parse(&bytes).map_err(|e| format!("{name}: {e}"))?);
        self.classes.insert(name.into(), c.clone());
        Ok(c)
    }

    /// The model a method of `net.minecraft.client.model.<class>` makes. Its arguments are taken for the plain ones:
    /// no deformation, zero, false.
    pub fn layer(&mut self, class: &str, method: &str, texture: [i32; 2]) -> Res<Layer> {
        let name = format!("net/minecraft/client/model/{class}");
        let c = self.class(&name)?;
        let kind = c.methods.keys().find(|m| m.0 == method && (m.1.contains("LayerDefinition;") || m.1.contains("MeshDefinition;"))).ok_or_else(|| format!("{class} has no {method}"))?.1.clone();
        let plain = arguments(&kind).into_iter().map(|k| match k {
            'F' => Value::Float(0.0),
            'L' => new(Object::Grow([0.0; 3])),
            _ => Value::Int(0),
        });
        self.steps = 0;
        let made = self.run(&name, method, &kind, plain.collect()).map_err(|e| format!("{class}.{method}: {e}"))?;
        let made = made.object()?;
        let made = made.borrow();
        match &*made {
            Object::Layer(l) => Ok(l.clone()),
            Object::Mesh(parts) => Ok(Layer { parts: parts.borrow().clone(), texture }),
            _ => Err(format!("{class}.{method} made no model")),
        }
    }

    fn run(&mut self, class: &str, method: &str, kind: &str, args: Vec<Value>) -> Res<Value> {
        let c = self.class(class)?;
        let (code, locals) = c.methods.get(&(method.into(), kind.into())).ok_or_else(|| format!("no method {class}.{method}"))?;
        let mut vars = args;
        vars.resize(vars.len().max(*locals), Value::Null);
        let mut stack: Vec<Value> = Vec::new();
        let mut at = 0usize;
        macro_rules! pop {
            () => {
                stack.pop().ok_or("the stack is empty")?
            };
        }
        loop {
            self.steps += 1;
            if self.steps > 100_000 {
                return Err("it does not end".into());
            }
            let op = *code.get(at).ok_or("ran off the end")?;
            let byte = |i: usize| code.get(at + i).copied().ok_or("cut short");
            let short = |i: usize| -> Res<u16> { Ok(u16::from_be_bytes([byte(i)?, byte(i + 1)?])) };
            let mut next = at + 1;
            match op {
                0x01 => stack.push(Value::Null),
                0x02..=0x08 => stack.push(Value::Int(op as i32 - 3)),
                0x0b..=0x0d => stack.push(Value::Float((op - 0x0b) as f32)),
                0x10 => {
                    stack.push(Value::Int(byte(1)? as i8 as i32));
                    next = at + 2;
                }
                0x11 => {
                    stack.push(Value::Int(short(1)? as i16 as i32));
                    next = at + 3;
                }
                0x12 | 0x13 => {
                    let i = if op == 0x12 { byte(1)? as u16 } else { short(1)? };
                    next = at + if op == 0x12 { 2 } else { 3 };
                    stack.push(match c.pool.get(i as usize) {
                        Some(Constant::Int(v)) => Value::Int(*v),
                        Some(Constant::Float(v)) => Value::Float(*v),
                        Some(Constant::Text(s)) => Value::Text(c.utf8(*s)?),
                        _ => return Err("a constant of another kind".into()),
                    });
                }
                // Loads and stores of ints, floats and objects.
                0x15 | 0x17 | 0x19 => {
                    stack.push(vars.get(byte(1)? as usize).cloned().ok_or("no such variable")?);
                    next = at + 2;
                }
                0x1a..=0x1d => stack.push(vars[(op - 0x1a) as usize].clone()),
                0x22..=0x25 => stack.push(vars[(op - 0x22) as usize].clone()),
                0x2a..=0x2d => stack.push(vars[(op - 0x2a) as usize].clone()),
                0x36 | 0x38 | 0x3a => {
                    let i = byte(1)? as usize;
                    *vars.get_mut(i).ok_or("no such variable")? = pop!();
                    next = at + 2;
                }
                0x3b..=0x3e => vars[(op - 0x3b) as usize] = pop!(),
                0x43..=0x46 => vars[(op - 0x43) as usize] = pop!(),
                0x4b..=0x4e => vars[(op - 0x4b) as usize] = pop!(),
                0x57 => {
                    pop!();
                }
                0x59 => {
                    let v = pop!();
                    stack.extend([v.clone(), v]);
                }
                0x60 | 0x64 | 0x68 | 0x6c => {
                    let (b, a) = (pop!().int()?, pop!().int()?);
                    stack.push(Value::Int(match op {
                        0x60 => a.wrapping_add(b),
                        0x64 => a.wrapping_sub(b),
                        0x68 => a.wrapping_mul(b),
                        _ => a.checked_div(b).ok_or("division by zero")?,
                    }));
                }
                0x62 | 0x66 | 0x6a | 0x6e => {
                    let (b, a) = (pop!().float()?, pop!().float()?);
                    stack.push(Value::Float(match op {
                        0x62 => a + b,
                        0x66 => a - b,
                        0x6a => a * b,
                        _ => a / b,
                    }));
                }
                0x74 => {
                    let v = pop!().int()?;
                    stack.push(Value::Int(-v));
                }
                0x76 => {
                    let v = pop!().float()?;
                    stack.push(Value::Float(-v));
                }
                0x86 => {
                    let v = pop!().int()?;
                    stack.push(Value::Float(v as f32));
                }
                0x99..=0x9e => {
                    let v = pop!().int()?;
                    let yes = [v == 0, v != 0, v < 0, v >= 0, v > 0, v <= 0][(op - 0x99) as usize];
                    next = if yes { (at as i64 + (short(1)? as i16) as i64) as usize } else { at + 3 };
                }
                0xa7 => next = (at as i64 + (short(1)? as i16) as i64) as usize,
                0xac | 0xae | 0xb0 => return Ok(pop!()),
                0xb1 => return Ok(Value::Null),
                0xb2 => {
                    let (class, name, _) = c.member(short(1)?)?;
                    next = at + 3;
                    stack.push(match (class.rsplit('/').next().unwrap_or(""), name.as_str()) {
                        ("PartPose", "ZERO") => new(Object::Pose([0.0; 6])),
                        ("CubeDeformation", "NONE") => new(Object::Grow([0.0; 3])),
                        _ => return Err(format!("unknown field {class}.{name}")),
                    });
                }
                0xb6..=0xb8 => {
                    let (class, name, kind) = c.member(short(1)?)?;
                    next = at + 3;
                    let mut args = Vec::new();
                    for _ in arguments(&kind) {
                        args.push(pop!());
                    }
                    args.reverse();
                    let this = if op == 0xb8 { None } else { Some(pop!()) };
                    let out = if class.starts_with(BUILDERS) {
                        call(class.rsplit('/').next().unwrap_or(""), &name, &kind, this, &args)?
                    } else if this.is_none() {
                        self.run(&class, &name, &kind, args)?
                    } else {
                        return Err(format!("unknown method {class}.{name}"));
                    };
                    if !kind.ends_with(")V") {
                        stack.push(out);
                    }
                }
                0xbb => {
                    stack.push(new(Object::Raw));
                    next = at + 3;
                }
                0xc0 => next = at + 3,
                _ => return Err(format!("unknown instruction {op:#x}")),
            }
            at = next;
        }
    }
}

/// The builder classes.
fn call(class: &str, name: &str, kind: &str, this: Option<Value>, a: &[Value]) -> Res<Value> {
    let floats = |from: usize| -> Res<Vec<f32>> { a[from..].iter().take_while(|v| matches!(v, Value::Float(_))).map(Value::float).collect() };
    let unknown = || Err(format!("unknown method {class}.{name}{kind}"));
    match (class, name) {
        ("PartPose", "offset" | "rotation" | "offsetAndRotation") => {
            let f = floats(0)?;
            let mut p = [0.0; 6];
            let from = if name == "rotation" { 3 } else { 0 };
            p.get_mut(from..from + f.len()).ok_or("too many numbers")?.copy_from_slice(&f);
            return Ok(new(Object::Pose(p)));
        }
        ("CubeListBuilder", "create") => return Ok(new(Object::Builder { cubes: Vec::new(), uv: [0, 0], mirror: false })),
        ("LayerDefinition", "create") => {
            let mesh = a[0].object()?;
            let Object::Mesh(parts) = &*mesh.borrow() else { return Err("no mesh".into()) };
            return Ok(new(Object::Layer(Layer { parts: parts.borrow().clone(), texture: [a[1].int()?, a[2].int()?] })));
        }
        _ => {}
    }
    let Some(me) = this else { return unknown() };
    let object = me.object()?;
    let mut o = object.borrow_mut();
    if name == "<init>" {
        *o = match class {
            "MeshDefinition" => Object::Mesh(Rc::new(RefCell::new(vec![Part { name: "root".into(), ..Default::default() }]))),
            "CubeDeformation" => match floats(0)?[..] {
                [g] => Object::Grow([g; 3]),
                [x, y, z] => Object::Grow([x, y, z]),
                _ => return unknown(),
            },
            _ => return unknown(),
        };
        return Ok(Value::Null);
    }
    match (&mut *o, name) {
        (Object::Mesh(parts), "getRoot") => Ok(new(Object::Part(parts.clone(), 0))),
        (Object::Pose(p), "x" | "y" | "z" | "xRot" | "yRot" | "zRot") => Ok(Value::Float(p[["x", "y", "z", "xRot", "yRot", "zRot"].iter().position(|n| *n == name).unwrap()])),
        (Object::Grow(g), "extend") => {
            let f = floats(0)?;
            let more = match f[..] {
                [v] => [v; 3],
                [x, y, z] => [x, y, z],
                _ => return unknown(),
            };
            Ok(new(Object::Grow(std::array::from_fn(|i| g[i] + more[i]))))
        }
        (Object::Builder { uv, .. }, "texOffs") => {
            *uv = [a[0].int()?, a[1].int()?];
            Ok(me)
        }
        (Object::Builder { mirror, .. }, "mirror") => {
            *mirror = a.first().map_or(Ok(1), Value::int)? != 0;
            Ok(me)
        }
        (Object::Builder { cubes, uv, mirror }, "addBox") => {
            // A name may come first; it means nothing to the shape.
            let from = matches!(a[0], Value::Text(_)) as usize;
            let f = floats(from)?;
            let [x, y, z, w, h, d] = f[..] else { return unknown() };
            let mut cube = Cube { from: [x, y, z], size: [w, h, d], grow: [0.0; 3], uv: *uv, mirror: *mirror };
            for v in &a[from + 6..] {
                match v {
                    Value::Int(m) => cube.mirror = *m != 0,
                    Value::Ref(_) => cube.grow = v.grow()?,
                    _ => return unknown(),
                }
            }
            cubes.push(cube);
            Ok(me)
        }
        (Object::Part(parts, at), "addOrReplaceChild") => {
            let cubes = match &*a[1].object()?.borrow() {
                Object::Builder { cubes, .. } => cubes.clone(),
                _ => return unknown(),
            };
            let part = Part { name: a[0].text()?, parent: Some(*at), pose: a[2].pose()?, cubes };
            let mut all = parts.borrow_mut();
            let i = match all.iter().position(|p| p.parent == part.parent && p.name == part.name) {
                Some(i) => {
                    all[i] = part;
                    i
                }
                None => {
                    all.push(part);
                    all.len() - 1
                }
            };
            Ok(new(Object::Part(parts.clone(), i)))
        }
        (Object::Part(parts, at), "getChild") => {
            let want = a[0].text()?;
            let i = parts.borrow().iter().position(|p| p.parent == Some(*at) && p.name == want).ok_or_else(|| format!("no part {want}"))?;
            Ok(new(Object::Part(parts.clone(), i)))
        }
        _ => unknown(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A class with one method, as javac would write it.
    fn class(pool: &[Vec<u8>], name: u16, kind: u16, code: u16, body: &[u8]) -> Vec<u8> {
        let two = |v: usize| (v as u16).to_be_bytes();
        let four = |v: usize| (v as u32).to_be_bytes();
        let mut o = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 69];
        o.extend(two(pool.len() + 1));
        pool.iter().for_each(|c| o.extend(c));
        // Flags, this, super, no interfaces, no fields, one method with one attribute.
        o.extend([0; 6]);
        o.extend([0, 0, 0, 0, 0, 1, 0, 9]);
        o.extend([two(name as usize), two(kind as usize), two(1), two(code as usize)].concat());
        o.extend(four(body.len() + 12));
        o.extend([two(9), two(1)].concat());
        o.extend(four(body.len()));
        o.extend(body);
        o.extend([0; 4]);
        o.extend([0, 0]);
        o
    }
    #[test]
    fn a_model_is_read_from_the_code_that_builds_it() {
        let geom = "net/minecraft/client/model/geom/";
        let mut pool: Vec<Vec<u8>> = Vec::new();
        let mut add = |c: Vec<u8>| {
            pool.push(c);
            pool.len() as u16
        };
        let text = |s: &str| [&[1u8][..], &(s.len() as u16).to_be_bytes(), s.as_bytes()].concat();
        let refer = |tag: u8, all: &[u16]| [vec![tag], all.iter().flat_map(|v| v.to_be_bytes()).collect()].concat();
        let member = |add: &mut dyn FnMut(Vec<u8>) -> u16, class: &str, name: &str, kind: &str| {
            let (c, n, k) = (add(text(&format!("{geom}{class}"))), add(text(name)), add(text(kind)));
            let (c, n) = (add(refer(7, &[c])), add(refer(12, &[n, k])));
            add(refer(10, &[c, n]))
        };
        let init = member(&mut add, "builders/MeshDefinition", "<init>", "()V");
        let root = member(&mut add, "builders/MeshDefinition", "getRoot", "()Lx;");
        let create = member(&mut add, "builders/CubeListBuilder", "create", "()Lx;");
        let at = member(&mut add, "builders/CubeListBuilder", "texOffs", "(II)Lx;");
        let cube = member(&mut add, "builders/CubeListBuilder", "addBox", "(FFFFFF)Lx;");
        let pose = member(&mut add, "PartPose", "offset", "(FFF)Lx;");
        let child = member(&mut add, "builders/PartDefinition", "addOrReplaceChild", "(Ljava/lang/String;Lx;Lx;)Lx;");
        let layer = member(&mut add, "builders/LayerDefinition", "create", "(Lx;II)Lx;");
        let head = add(text("head"));
        let head = add(refer(8, &[head]));
        let half = add([&[4u8][..], &(-2.5f32).to_be_bytes()].concat());
        let (name, kind, code) = (add(text("createBodyLayer")), add(text("()Lnet/LayerDefinition;")), add(text("Code")));
        let call = |op: u8, m: u16| vec![op, (m >> 8) as u8, m as u8];
        let body = [
            // var mesh = new MeshDefinition(); mesh.getRoot()
            vec![0xbb, 0, 0, 0x59], call(0xb7, init), vec![0x4b, 0x2a], call(0xb6, root),
            // .addOrReplaceChild("head", CubeListBuilder.create().texOffs(16, 3).addBox(-2.5, 0, 1, 2, 2, 1), PartPose.offset(0, 1, 2))
            vec![0x12, head as u8], call(0xb8, create), vec![0x10, 16, 0x06], call(0xb6, at),
            vec![0x12, half as u8, 0x0b, 0x0c, 0x0d, 0x0d, 0x0c], call(0xb6, cube), vec![0x0b, 0x0c, 0x0d], call(0xb8, pose), call(0xb6, child), vec![0x57],
            // return LayerDefinition.create(mesh, 64, 32)
            vec![0x2a, 0x10, 64, 0x10, 32], call(0xb8, layer), vec![0xb0],
        ].concat();
        let bytes = class(&pool, name, kind, code, &body);
        // An unpacked archive of one file.
        let path = std::env::temp_dir().join(format!("horizon-vita-class-{}.jar", std::process::id()));
        std::fs::write(&path, crate::java::tests::zip(&[("net/minecraft/client/model/Made.class", bytes)])).unwrap();
        let jar = Zip::open(&path).unwrap();
        let got = Models::new(&jar).layer("Made", "createBodyLayer", [0, 0]);
        std::fs::remove_file(&path).unwrap();
        let got = got.unwrap();
        assert_eq!(got.texture, [64, 32]);
        assert_eq!(got.parts.len(), 2);
        let want = Part { name: "head".into(), parent: Some(0), pose: [0.0, 1.0, 2.0, 0.0, 0.0, 0.0], cubes: vec![Cube { from: [-2.5, 0.0, 1.0], size: [2.0, 2.0, 1.0], grow: [0.0; 3], uv: [16, 3], mirror: false }] };
        assert_eq!(got.parts[1], want);
    }
}
