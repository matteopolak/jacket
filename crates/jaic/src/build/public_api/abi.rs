//! Resolved declaration layouts, not offsets assumed from a particular stdlib.
use std::sync::Arc;

use super::Operation;
use crate::{
    fxhash::HashMap,
    interp::{Interp, Trap},
    ir,
    types::TypeId,
};

#[derive(Clone)]
pub(crate) struct Field {
    pub name: String,
    pub offset: u64,
    pub ty: TypeId,
    pub promoted: bool,
}

#[derive(Clone)]
pub(crate) enum Kind {
    Scalar,
    String,
    Pointer(TypeId),
    Array {
        element: TypeId,
        count: Option<u64>,
        resizable: bool,
    },
    Record(Vec<Field>),
}

#[derive(Clone)]
pub(crate) struct Layout {
    pub size: u64,
    pub align: u64,
    pub name: String,
    pub kind: Kind,
    pub descriptor: Option<ir::GlobalId>,
}

/// What a record field the host reads or writes must hold.
#[derive(Clone, Copy)]
pub(crate) enum Need {
    /// An integer, enum, bool or pointer of at most 8 bytes.
    Scalar,
    Text,
    /// A view of strings.
    Texts,
    /// A resizable array of strings.
    GrowingTexts,
    /// A view of anything.
    View,
}

#[derive(Clone, Default)]
pub(crate) struct Schema {
    pub types: HashMap<TypeId, Layout>,
    pub enums: HashMap<TypeId, Vec<(String, i64)>>,
    /// The records the owning modules declare, by name.
    pub names: HashMap<String, TypeId>,
}

#[derive(Clone)]
pub(crate) struct Binding {
    pub operation: Operation,
    pub parameters: Vec<TypeId>,
    pub returns: Vec<(TypeId, bool)>,
    pub context: bool,
    pub schema: Arc<Schema>,
    /// The build options record and its defaults, for the operations that fill one.
    pub options: Option<(TypeId, ir::GlobalId)>,
}

impl Schema {
    pub(crate) fn get(&self, ty: TypeId) -> Result<&Layout, Trap> {
        self.types
            .get(&ty)
            .ok_or_else(|| Trap::new("compiler API has no layout for this type"))
    }

    /// Check that `ty` has a field at `path` holding a `need`.
    pub(crate) fn require(&self, ty: TypeId, path: &str, need: Need) -> Result<(), Trap> {
        let mut field = ty;

        for name in path.split('.') {
            field = self.field(field, name)?.1;
        }

        let layout = self.get(field)?;
        let holds = match (need, &layout.kind) {
            (Need::Scalar, Kind::Scalar | Kind::Pointer(_)) => layout.size <= 8,
            (Need::Text, Kind::String) => true,
            (
                Need::Texts,
                Kind::Array {
                    element,
                    count: None,
                    resizable: false,
                },
            ) => matches!(self.get(*element)?.kind, Kind::String),
            (
                Need::GrowingTexts,
                Kind::Array {
                    element,
                    count: None,
                    resizable: true,
                },
            ) => matches!(self.get(*element)?.kind, Kind::String),
            (
                Need::View,
                Kind::Array {
                    count: None,
                    resizable: false,
                    ..
                },
            ) => true,
            _ => false,
        };

        if holds {
            return Ok(());
        }

        let what = match need {
            Need::Scalar => "a number",
            Need::Text => "a string",
            Need::Texts => "a [] string",
            Need::GrowingTexts => "a [..] string",
            Need::View => "an array view",
        };

        Err(Trap::new(format!(
            "field `{path}` of {} must be {what}",
            self.get(ty)?.name
        )))
    }

    pub(crate) fn field(&self, ty: TypeId, name: &str) -> Result<(u64, TypeId), Trap> {
        let layout = self.get(ty)?;
        let Kind::Record(fields) = &layout.kind else {
            return Err(Trap::new(format!(
                "compiler API expected a record, got {}",
                layout.name
            )));
        };

        if let Some(field) = fields.iter().find(|field| field.name == name) {
            return Ok((field.offset, field.ty));
        }

        for field in fields.iter().filter(|field| field.promoted) {
            if let Ok((offset, ty)) = self.field(field.ty, name) {
                return Ok((field.offset + offset, ty));
            }
        }

        Err(Trap::new(format!(
            "compiler API record {} has no field `{name}`",
            layout.name
        )))
    }

    pub(crate) fn named(&self, name: &str) -> Result<TypeId, Trap> {
        self.names
            .get(name)
            .copied()
            .ok_or_else(|| Trap::new(format!("compiler API needs the {name} record")))
    }

    pub(crate) fn pointed(&self, ty: TypeId) -> Result<TypeId, Trap> {
        match self.get(ty)?.kind {
            Kind::Pointer(inner) => Ok(inner),
            _ => Err(Trap::new("compiler API expected a pointer")),
        }
    }

    pub(crate) fn read_number(
        &self,
        interp: &Interp,
        ty: TypeId,
        address: u64,
    ) -> Result<u64, Trap> {
        let size = self.get(ty)?.size as usize;

        if size > 8 {
            return Err(Trap::new("compiler API expected a scalar"));
        }

        let bytes = interp
            .read(address, size)
            .ok_or_else(|| Trap::unreadable(address, size))?;
        Ok(interp.data_layout().read_uint(&bytes))
    }

    pub(crate) fn write_number(
        &self,
        interp: &mut Interp,
        ty: TypeId,
        address: u64,
        value: u64,
    ) -> Result<(), Trap> {
        let size = self.get(ty)?.size as usize;

        if size > 8 {
            return Err(Trap::new("compiler API expected a scalar"));
        }

        let mut bytes = [0; 8];

        interp.data_layout().write_uint(&mut bytes[..size], value);
        write(interp, address, &bytes[..size])
    }
}

pub(super) fn write(interp: &mut Interp, address: u64, bytes: &[u8]) -> Result<(), Trap> {
    if interp.write(address, bytes) {
        Ok(())
    } else {
        Err(Trap::unwritable(address, bytes.len()))
    }
}

pub(super) fn bytes(interp: &Interp, address: u64, size: usize) -> Result<Vec<u8>, Trap> {
    interp
        .read(address, size)
        .ok_or_else(|| Trap::unreadable(address, size))
}

pub(super) fn view(interp: &Interp, address: u64) -> Result<(u64, u64), Trap> {
    interp.read_view(address).ok_or_else(|| {
        Trap::unreadable(address, interp.data_layout().builtins().view.size as usize)
    })
}

pub(super) fn string(interp: &Interp, address: u64) -> Result<String, Trap> {
    let (count, data) = view(interp, address)?;

    Ok(String::from_utf8_lossy(&bytes(
        interp,
        data,
        usize::try_from(count).map_err(|_| Trap::new("invalid string size"))?,
    )?)
    .into_owned())
}

pub(super) fn put_view(
    interp: &mut Interp,
    address: u64,
    count: u64,
    data: u64,
) -> Result<(), Trap> {
    let layout = *interp.data_layout();
    let mut bytes = vec![0; layout.builtins().view.size as usize];

    layout.write_view(&mut bytes, count, data);
    write(interp, address, &bytes)
}

pub(super) fn put_string(interp: &mut Interp, address: u64, text: &[u8]) -> Result<(), Trap> {
    let data = interp.register_data_global(text, 1, false, 1)?;
    put_view(interp, address, text.len() as u64, data)
}
