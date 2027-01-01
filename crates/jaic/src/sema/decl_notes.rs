//! The notes of a procedure, struct or enum: those written on the literal and those after its
//! closing `}`, which the parser gives the declaration.
use crate::sema::ast;

/// `own` followed by the notes of `trailing` that it does not already hold.
pub(in crate::sema) fn merged<'a>(
    own: &'a [ast::Note],
    trailing: &'a [ast::Note],
) -> Vec<&'a ast::Note> {
    let mut notes: Vec<&ast::Note> = own.iter().collect();

    for note in trailing {
        if !notes.iter().any(|n| n.span == note.span) {
            notes.push(note);
        }
    }

    notes
}
