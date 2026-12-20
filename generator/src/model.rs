// Adapted from `tutti-vst3-sys`'s generator, itself adapted from `com-scrape`
// (https://github.com/coupler-rs/vst3-rs), Copyright (c) Micah Johnston, MIT OR Apache-2.0; see
// NOTICE. Changes: the model of a C header (no namespaces, bases or virtual methods), function
// pointer types, and constants that exist on some targets only.

//! The model of the parsed headers, and the merge of one model per target into a single one.
//!
//! The headers are parsed once per target. What the targets may disagree on is the layout of a
//! record, the value of a constant and whether a constant exists; each is kept as [`Variants`],
//! the values with the targets that have them. Everything else must be identical and
//! [`Model::merge`] fails, naming the item, when it is not.

/// An index into [`crate::targets::TARGETS`].
pub type TargetId = usize;

/// The values a property takes over the targets: each distinct value with the targets that have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Variants<T> {
    groups: Vec<(Vec<TargetId>, T)>,
}

impl<T: Clone + PartialEq> Variants<T> {
    pub fn single(target: TargetId, value: T) -> Variants<T> {
        Variants {
            groups: vec![(vec![target], value)],
        }
    }

    pub fn groups(&self) -> &[(Vec<TargetId>, T)] {
        &self.groups
    }

    /// Adds the values of `other`: a value equal to one of a group joins it, any other opens a
    /// group.
    fn absorb(&mut self, other: Variants<T>) {
        for (targets, value) in other.groups {
            match self.groups.iter_mut().find(|group| group.1 == value) {
                Some(group) => group.0.extend(&targets),
                None => self.groups.push((targets, value)),
            }
        }
    }
}

/// Where an item is declared: the header's name and the line.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Location {
    pub file: String,
    pub line: u32,
}

impl std::fmt::Display for Location {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}:{}", self.file, self.line)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    pub typedefs: Vec<Typedef>,
    pub records: Vec<Record>,
    /// Records the headers declare and never define: the opaque types behind the refs.
    pub opaque: Vec<Opaque>,
    pub constants: Vec<Constant>,
}

impl Model {
    pub fn new() -> Model {
        Model {
            typedefs: Vec::new(),
            records: Vec::new(),
            opaque: Vec::new(),
            constants: Vec::new(),
        }
    }

    /// Orders every list by where the header declares it, so the output does not depend on the
    /// order clang visits in.
    pub fn sort(&mut self) {
        self.typedefs.sort_by(|a, b| a.location.cmp(&b.location));
        self.records.sort_by(|a, b| a.location.cmp(&b.location));
        self.opaque.sort_by(|a, b| a.location.cmp(&b.location));
        self.constants.sort_by(|a, b| a.location.cmp(&b.location));
    }

    /// Merges the model parsed for another target into this one.
    pub fn merge(&mut self, other: Model) -> Result<(), String> {
        same_names(&self.typedefs, &other.typedefs, |t| &t.name, "typedefs")?;
        for (own, other) in self.typedefs.iter().zip(other.typedefs) {
            if *own != other {
                return Err(format!(
                    "the typedef {} differs between targets: {:?} against {:?}",
                    own.name, own.type_, other.type_
                ));
            }
        }

        same_names(&self.records, &other.records, |r| &r.name, "records")?;
        for (own, other) in self.records.iter_mut().zip(other.records) {
            let name = own.name.clone();
            own.merge(other).map_err(|e| format!("{name}: {e}"))?;
        }

        same_names(&self.opaque, &other.opaque, |r| &r.name, "opaque records")?;

        // A constant may exist on some targets only (the generations the header offers on x86).
        for other in other.constants {
            match self.constants.iter_mut().find(|c| c.name == other.name) {
                Some(own) => {
                    if own.type_ != other.type_ {
                        return Err(format!(
                            "the type of the constant {} differs between targets",
                            own.name
                        ));
                    }
                    own.value.absorb(other.value);
                }
                None => self.constants.push(other),
            }
        }
        self.sort();
        Ok(())
    }
}

impl Model {
    /// Checks what the merge cannot: the layout clang gave each record is the packing the header
    /// declares, each integer constant fits its type, and every versioned struct has its
    /// `k...MinSize` constant.
    pub fn validate(&self) -> Result<(), String> {
        for record in &self.records {
            for (targets, layout) in record.layout.groups() {
                for &target in targets {
                    let t = &crate::targets::TARGETS[target];
                    let expected = if record.packed {
                        layout.field_align.min(t.pack)
                    } else {
                        layout.field_align
                    };
                    if layout.align != expected {
                        return Err(format!(
                            "{} has alignment {} on {}: expected {expected} ({})",
                            record.name,
                            layout.align,
                            t.clang,
                            if record.packed {
                                format!("packed by {}", t.pack)
                            } else {
                                "not packed".to_string()
                            }
                        ));
                    }
                }
            }
            if record.is_versioned() {
                let min = format!("k{}MinSize", record.name);
                if !self.constants.iter().any(|c| c.name == min) {
                    return Err(format!(
                        "{} is versioned (it starts with structSize) but the header has no {min}",
                        record.name
                    ));
                }
            }
        }
        for constant in &self.constants {
            for (_, value) in constant.value.groups() {
                let Value::Int(value) = value else { continue };
                let (min, max) = self.integer_range(&constant.type_).ok_or_else(|| {
                    format!(
                        "the constant {} has the type {:?}, which is not an integer",
                        constant.name, constant.type_
                    )
                })?;
                if !(min..=max).contains(&i128::from(*value)) {
                    return Err(format!(
                        "the constant {} = {value} does not fit its type {:?}",
                        constant.name, constant.type_
                    ));
                }
            }
        }
        Ok(())
    }

    /// The range of an integer type, looking through typedefs.
    fn integer_range(&self, type_: &Type) -> Option<(i128, i128)> {
        match type_ {
            Type::Signed(n) => Some((-(1i128 << (8 * n - 1)), (1i128 << (8 * n - 1)) - 1)),
            Type::Unsigned(n) => Some((0, (1i128 << (8 * n)) - 1)),
            // Every supported target is 64-bit.
            Type::Usize => Some((0, (1i128 << 64) - 1)),
            Type::Typedef(name) => {
                let typedef = self.typedefs.iter().find(|t| &t.name == name)?;
                self.integer_range(&typedef.type_)
            }
            Type::UInt => Some((0, (1i128 << 32) - 1)),
            Type::Int => Some((-(1i128 << 31), (1i128 << 31) - 1)),
            _ => None,
        }
    }
}

fn same_names<T>(a: &[T], b: &[T], name: impl Fn(&T) -> &String, what: &str) -> Result<(), String> {
    if a.iter().map(&name).eq(b.iter().map(&name)) {
        Ok(())
    } else {
        let only_a: Vec<_> = a
            .iter()
            .map(&name)
            .filter(|n| !b.iter().any(|x| name(x) == *n))
            .collect();
        let only_b: Vec<_> = b
            .iter()
            .map(&name)
            .filter(|n| !a.iter().any(|x| name(x) == *n))
            .collect();
        Err(format!(
            "the {what} differ between targets: only in the first {only_a:?}, only in the other {only_b:?}"
        ))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Typedef {
    pub name: String,
    pub type_: Type,
    pub location: Location,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Opaque {
    pub name: String,
    pub location: Location,
}

/// The layout clang gives a record on one target.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub size: usize,
    pub align: usize,
    /// The byte offset of each of the record's `fields`, in order.
    pub offsets: Vec<usize>,
    /// The largest alignment of the record's fields, as clang gives them.
    pub field_align: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub name: String,
    pub fields: Vec<Field>,
    pub location: Location,
    /// Whether the header declares the record under its `#pragma pack`: the target's packing
    /// applies to it.
    pub packed: bool,
    pub layout: Variants<Layout>,
}

impl Record {
    /// Whether the record is one of the versioned structs: its first member is `structSize`.
    pub fn is_versioned(&self) -> bool {
        self.fields.first().is_some_and(|f| f.name == "structSize")
    }

    fn merge(&mut self, other: Record) -> Result<(), String> {
        if self.fields != other.fields {
            return Err("the fields differ between targets".to_string());
        }
        self.layout.absorb(other.layout);
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub type_: Type,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub type_: Type,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionType {
    pub params: Vec<Param>,
    pub result: Type,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constant {
    pub name: String,
    /// The type of the constant's integer, a typedef or `usize`; strings and words ignore it.
    pub type_: Type,
    pub value: Variants<Value>,
    pub location: Location,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Int(i64),
    /// A `float` constant, kept as the `f64` it widens to.
    Float(f64),
    /// A string the headers use as a NUL-terminated C string (`&CStr`).
    CStr(String),
    /// A string that is a name, not a C string (`&str`).
    Str(String),
    /// The four words of a VST3 `DECLARE_CLASS_IID`.
    Words([u32; 4]),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Type {
    Void,
    Char,
    SChar,
    UChar,
    Short,
    UShort,
    Int,
    UInt,
    Long,
    ULong,
    LongLong,
    ULongLong,
    Float,
    Double,
    /// `intN_t`, in bytes.
    Signed(usize),
    /// `uintN_t`, in bytes.
    Unsigned(usize),
    /// `size_t`.
    Usize,
    Pointer {
        is_const: bool,
        pointee: Box<Type>,
    },
    /// A pointer to a function: nullable, so `Option<unsafe extern "C" fn>`.
    FnPointer(Box<FunctionType>),
    Record(String),
    Typedef(String),
    Array(usize, Box<Type>),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record(field: Type, size: usize, target: TargetId) -> Record {
        Record {
            name: "R".to_string(),
            fields: vec![Field {
                name: "x".to_string(),
                type_: field,
            }],
            location: Location {
                file: "h.h".to_string(),
                line: 1,
            },
            packed: true,
            layout: Variants::single(
                target,
                Layout {
                    size,
                    align: size,
                    offsets: vec![0],
                    field_align: size,
                },
            ),
        }
    }

    fn model_of(record: Record) -> Model {
        let mut model = Model::new();
        model.records.push(record);
        model
    }

    fn constant(value: i64, target: TargetId) -> Model {
        let mut model = Model::new();
        model.constants.push(Constant {
            name: "k".to_string(),
            type_: Type::Typedef("ARAInt32".to_string()),
            value: Variants::single(target, Value::Int(value)),
            location: Location {
                file: "h.h".to_string(),
                line: 1,
            },
        });
        model
    }

    #[test]
    fn equal_layouts_merge_into_one_group() {
        let mut a = model_of(record(Type::Int, 4, 0));
        a.merge(model_of(record(Type::Int, 4, 1))).unwrap();
        let groups = a.records[0].layout.groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, vec![0, 1]);
    }

    #[test]
    fn different_layouts_stay_apart_with_their_targets() {
        let mut a = model_of(record(Type::Int, 4, 0));
        a.merge(model_of(record(Type::Int, 8, 1))).unwrap();
        a.merge(model_of(record(Type::Int, 4, 2))).unwrap();
        let groups = a.records[0].layout.groups();
        assert_eq!(groups.len(), 2);
        assert_eq!((groups[0].0.clone(), groups[0].1.size), (vec![0, 2], 4));
        assert_eq!((groups[1].0.clone(), groups[1].1.size), (vec![1], 8));
    }

    #[test]
    fn a_field_of_another_type_is_an_error() {
        let mut a = model_of(record(Type::Int, 4, 0));
        let error = a.merge(model_of(record(Type::Long, 4, 1))).unwrap_err();
        assert!(
            error.contains('R') && error.contains("fields differ"),
            "{error}"
        );
    }

    #[test]
    fn a_constant_may_differ_per_target() {
        let mut a = constant(-1, 0);
        a.merge(constant(-2, 1)).unwrap();
        assert_eq!(a.constants[0].value.groups().len(), 2);
    }

    #[test]
    fn a_constant_may_exist_on_some_targets_only() {
        let mut a = constant(1, 0);
        a.merge(Model::new()).unwrap();
        a.merge(constant(1, 2)).unwrap();
        let groups = a.constants[0].value.groups();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].0, vec![0, 2]);
    }

    #[test]
    fn a_record_missing_on_a_target_is_an_error() {
        let mut a = model_of(record(Type::Int, 4, 0));
        let error = a.merge(Model::new()).unwrap_err();
        assert!(error.contains("records differ"), "{error}");
    }
}
