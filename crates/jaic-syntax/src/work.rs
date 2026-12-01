//! A count of the tokens the lexer makes and the parser reads, for tests that check work
//! grows in proportion to the input. Outside this crate's tests every call compiles to nothing.
//!
//! A parser read of the token list goes through `Parser::tok_at`, `Parser::token_at` or
//! [`counted`], so a scan that reads ahead through the rest of the file shows in the count.

use crate::lexer::Token;

#[cfg(test)]
thread_local! {
    static TOKENS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Count `n` tokens made or read.
#[inline(always)]
pub(crate) fn visit(n: usize) {
    #[cfg(test)]
    TOKENS.with(|count| count.set(count.get() + n as u64));
    #[cfg(not(test))]
    let _ = n;
}

/// `tokens`, counting each one read.
///
/// ```ignore
/// let commas = counted(&tokens[from..close]).filter(|t| t.tok == Tok::Punct(P::Comma)).count();
/// ```
#[inline(always)]
pub(crate) fn counted(tokens: &[Token]) -> impl Iterator<Item = &Token> {
    tokens.iter().inspect(|_| visit(1))
}

/// The tokens `f` made and read on this thread.
#[cfg(test)]
pub(crate) fn measure<T>(f: impl FnOnce() -> T) -> (T, u64) {
    let before = TOKENS.with(std::cell::Cell::get);
    let result = f();

    (result, TOKENS.with(std::cell::Cell::get) - before)
}
