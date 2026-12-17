//! `#[derive(StructEq)]`: see the `structeq` crate.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{ToTokens, format_ident, quote};
use syn::{Data, DeriveInput, Fields, Index, parse_macro_input, parse_quote};

/// Derive `structeq::StructEq`: two values are equal when they are the same variant and every
/// field is equal by `StructEq`. `#[struct_eq(Context)]` makes it `StructEq<Context>`, for types
/// that hold ones that read the context; without it the impl holds for every context.
#[proc_macro_derive(StructEq, attributes(struct_eq))]
pub fn derive_struct_eq(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    expand(input).into()
}

fn expand(mut input: DeriveInput) -> Tokens {
    let name = &input.ident;
    let body = match &input.data {
        Data::Struct(data) => struct_body(&data.fields),
        Data::Enum(data) => {
            let arms = data.variants.iter().map(|variant| {
                let ident = &variant.ident;
                let (left, right, test) = bindings(&variant.fields);

                quote! { (Self::#ident #left, Self::#ident #right) => #test, }
            });
            let fallback = if data.variants.len() > 1 {
                quote! { _ => false, }
            } else {
                quote! {}
            };

            quote! { match (self, other) { #(#arms)* #fallback } }
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "StructEq cannot be derived for a union")
                .to_compile_error();
        }
    };

    let context: Option<syn::Type> = match input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("struct_eq"))
        .map(syn::Attribute::parse_args)
    {
        Some(Ok(ty)) => Some(ty),
        Some(Err(error)) => return error.to_compile_error(),
        None => None,
    };
    let cx_type: syn::Type = context.clone().unwrap_or_else(|| parse_quote!(__Cx));

    for param in input.generics.type_params_mut() {
        param
            .bounds
            .push(parse_quote!(::structeq::StructEq<#cx_type>));
    }

    // The type is named by its own parameters; the context parameter is only the impl's.
    let ty_generics = input.generics.split_for_impl().1.to_token_stream();

    if context.is_none() {
        input.generics.params.push(parse_quote!(__Cx: ?Sized));
    }

    let (impl_generics, _, where_clause) = input.generics.split_for_impl();

    quote! {
        impl #impl_generics ::structeq::StructEq<#cx_type> for #name #ty_generics #where_clause {
            #[allow(clippy::match_single_binding, unused_variables)]
            fn struct_eq(&self, other: &Self, cx: &#cx_type) -> bool {
                #body
            }
        }
    }
}

/// The comparison of two structs, through `self.field` and `other.field`.
fn struct_body(fields: &Fields) -> Tokens {
    let tests: Vec<Tokens> = match fields {
        Fields::Named(named) => named
            .named
            .iter()
            .map(|field| {
                let ident = &field.ident;

                quote! { ::structeq::StructEq::struct_eq(&self.#ident, &other.#ident, cx) }
            })
            .collect(),
        Fields::Unnamed(unnamed) => (0..unnamed.unnamed.len())
            .map(|at| {
                let at = Index::from(at);

                quote! { ::structeq::StructEq::struct_eq(&self.#at, &other.#at, cx) }
            })
            .collect(),
        Fields::Unit => Vec::new(),
    };

    quote! { true #(&& #tests)* }
}

/// The patterns binding a variant's fields on each side, and the test that they are equal.
fn bindings(fields: &Fields) -> (Tokens, Tokens, Tokens) {
    let pair = |at: usize| (format_ident!("l{at}"), format_ident!("r{at}"));
    let tests = |count: usize| {
        (0..count).map(|at| {
            let (l, r) = pair(at);

            quote! { ::structeq::StructEq::struct_eq(#l, #r, cx) }
        })
    };

    match fields {
        Fields::Named(named) => {
            let names: Vec<_> = named.named.iter().map(|f| &f.ident).collect();
            let left = names.iter().enumerate().map(|(at, n)| {
                let (l, _) = pair(at);

                quote! { #n: #l }
            });
            let right = names.iter().enumerate().map(|(at, n)| {
                let (_, r) = pair(at);

                quote! { #n: #r }
            });
            let tests = tests(names.len());

            (
                quote! { { #(#left),* } },
                quote! { { #(#right),* } },
                quote! { true #(&& #tests)* },
            )
        }
        Fields::Unnamed(unnamed) => {
            let count = unnamed.unnamed.len();
            let left = (0..count).map(|at| pair(at).0);
            let right = (0..count).map(|at| pair(at).1);
            let tests = tests(count);

            (
                quote! { ( #(#left),* ) },
                quote! { ( #(#right),* ) },
                quote! { true #(&& #tests)* },
            )
        }
        Fields::Unit => (quote! {}, quote! {}, quote! { true }),
    }
}
