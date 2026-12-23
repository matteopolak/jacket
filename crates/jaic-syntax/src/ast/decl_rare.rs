//! The rarely used parts of a declaration.
use super::{Decl, DeclRare, Expr, Foreign, Ident, UsingFilter};
use crate::lexicon::directive;

impl DeclRare {
    fn is_empty(&self) -> bool {
        self.extra_values.is_empty()
            && self.existing.is_empty()
            && self.targets.is_empty()
            && self.using_filter.is_none()
            && self.backtick_names.is_empty()
            && self.align.is_none()
            && self.flags.is_empty()
            && self.deprecated_message.is_none()
            && self.export_name.is_none()
            && self.foreign.is_none()
            && self.union_tag.is_none()
    }
}

impl Decl {
    /// Sets the rare fields; `None` is stored when they are all empty.
    pub fn set_rare(&mut self, rare: DeclRare) {
        self.rare = if rare.is_empty() {
            None
        } else {
            Some(Box::new(rare))
        };
    }

    /// Drops the rare box when every field in it is empty.
    pub fn trim_rare(&mut self) {
        if self.rare.as_ref().is_some_and(|r| r.is_empty()) {
            self.rare = None;
        }
    }

    /// The rare fields for in-place edits (created empty on first use).
    pub fn rare_mut(&mut self) -> &mut DeclRare {
        self.rare.get_or_insert_with(Default::default)
    }

    /// [`DeclRare::extra_values`], empty when there are none.
    pub fn extra_values(&self) -> &[Expr] {
        self.rare.as_ref().map_or(&[], |r| &r.extra_values)
    }

    /// [`DeclRare::existing`], empty when there are none.
    pub fn existing(&self) -> &[bool] {
        self.rare.as_ref().map_or(&[], |r| &r.existing)
    }

    /// [`DeclRare::targets`], empty when there are none.
    pub fn targets(&self) -> &[Option<Expr>] {
        self.rare.as_ref().map_or(&[], |r| &r.targets)
    }

    /// [`DeclRare::using_filter`].
    pub fn using_filter(&self) -> Option<&UsingFilter> {
        self.rare.as_ref().and_then(|r| r.using_filter.as_ref())
    }

    /// [`DeclRare::backtick_names`], empty when there are none.
    pub fn backtick_names(&self) -> &[bool] {
        self.rare.as_ref().map_or(&[], |r| &r.backtick_names)
    }

    /// [`DeclRare::align`].
    pub fn align(&self) -> Option<&Expr> {
        self.rare.as_ref().and_then(|r| r.align.as_ref())
    }

    /// [`DeclRare::flags`], empty when there are none.
    pub fn flags(&self) -> &[Ident] {
        self.rare.as_ref().map_or(&[], |r| &r.flags)
    }

    /// `#deprecated` after the declaration: `Some` when written, holding the message if one
    /// follows.
    pub fn deprecated_flag(&self) -> Option<Option<&[u8]>> {
        let rare = self.rare.as_ref()?;

        let deprecated = rare.flags.iter().any(|f| f.name.as_str() == "deprecated");

        deprecated.then_some(rare.deprecated_message.as_deref())
    }

    /// Whether `#program_export` marks the declaration.
    pub fn is_exported(&self) -> bool {
        self.flags()
            .iter()
            .any(|f| f.name.as_str() == directive::PROGRAM_EXPORT)
    }

    /// [`DeclRare::export_name`].
    pub fn export_name(&self) -> Option<&[u8]> {
        self.rare.as_ref().and_then(|r| r.export_name.as_deref())
    }

    /// [`DeclRare::foreign`].
    pub fn foreign(&self) -> Option<&Foreign> {
        self.rare.as_ref().and_then(|r| r.foreign.as_ref())
    }

    /// [`DeclRare::union_tag`].
    pub fn union_tag(&self) -> Option<&Expr> {
        self.rare.as_ref().and_then(|r| r.union_tag.as_ref())
    }
}
