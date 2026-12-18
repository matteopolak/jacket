//! `#[derive(Codec)]`: see the `jaic-codec` crate.
use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Fields, Index, parse_macro_input};

/// Derive `jaic_codec::Encode` and `jaic_codec::Decode`: a struct is its fields in order, an
/// enum is the number of its variant and then the fields. A field marked `#[codec(skip)]` is not
/// written and is `Default` when read.
#[proc_macro_derive(Codec, attributes(codec))]
pub fn derive_codec(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);

    expand(&input).into()
}

fn skipped(field: &syn::Field) -> bool {
    field.attrs.iter().any(|a| a.path().is_ident("codec"))
}

/// The statements writing the fields bound to `names`, and the expression making them again.
fn field_code(
    path: &Tokens,
    fields: &Fields,
    binding: impl Fn(usize) -> Tokens,
) -> (Tokens, Tokens) {
    let write = |at: usize, field: &syn::Field| {
        if skipped(field) {
            quote! {}
        } else {
            let value = binding(at);

            quote! { ::jaic_codec::Encode::encode(#value, out); }
        }
    };
    let read = |field: &syn::Field| {
        if skipped(field) {
            quote! { ::std::default::Default::default() }
        } else {
            quote! { ::jaic_codec::Decode::decode(input)? }
        }
    };

    match fields {
        Fields::Named(named) => {
            let writes = named.named.iter().enumerate().map(|(at, f)| write(at, f));
            let reads = named.named.iter().map(|f| {
                let ident = &f.ident;
                let value = read(f);

                quote! { #ident: #value }
            });

            (quote! { #(#writes)* }, quote! { #path { #(#reads),* } })
        }
        Fields::Unnamed(unnamed) => {
            let writes = unnamed
                .unnamed
                .iter()
                .enumerate()
                .map(|(at, f)| write(at, f));
            let reads = unnamed.unnamed.iter().map(read);

            (quote! { #(#writes)* }, quote! { #path ( #(#reads),* ) })
        }
        Fields::Unit => (quote! {}, quote! { #path }),
    }
}

fn expand(input: &DeriveInput) -> Tokens {
    let name = &input.ident;
    let (generics, types, wheres) = input.generics.split_for_impl();
    let (encode, decode) = match &input.data {
        Data::Struct(data) => {
            let access = |at: usize| {
                if let Fields::Named(named) = &data.fields {
                    let ident = &named.named[at].ident;

                    quote! { &self.#ident }
                } else {
                    let at = Index::from(at);

                    quote! { &self.#at }
                }
            };
            let (write, read) = field_code(&quote! { #name }, &data.fields, access);

            (write, quote! { Some(#read) })
        }
        Data::Enum(data) => {
            let mut encode_arms = Vec::new();
            let mut decode_arms = Vec::new();

            for (tag, variant) in data.variants.iter().enumerate() {
                let ident = &variant.ident;
                let tag = tag as u32;
                let bound = |at: usize| {
                    let b = format_ident!("f{at}");

                    quote! { #b }
                };
                let (write, _) = field_code(&quote! { #name::#ident }, &variant.fields, bound);
                let (_, read) = field_code(&quote! { #name::#ident }, &variant.fields, bound);
                let pattern = match &variant.fields {
                    Fields::Named(named) => {
                        let binds = named.named.iter().enumerate().map(|(at, f)| {
                            let ident = &f.ident;
                            let b = format_ident!("f{at}");

                            quote! { #ident: #b }
                        });

                        quote! { { #(#binds),* } }
                    }
                    Fields::Unnamed(unnamed) => {
                        let binds = (0..unnamed.unnamed.len()).map(|at| format_ident!("f{at}"));

                        quote! { ( #(#binds),* ) }
                    }
                    Fields::Unit => quote! {},
                };

                encode_arms.push(quote! {
                    #name::#ident #pattern => {
                        ::jaic_codec::Encode::encode(&#tag, out);
                        #write
                    }
                });
                decode_arms.push(quote! { #tag => Some(#read), });
            }

            (
                quote! { match self { #(#encode_arms)* } },
                quote! {
                    match <u32 as ::jaic_codec::Decode>::decode(input)? {
                        #(#decode_arms)*
                        _ => None,
                    }
                },
            )
        }
        Data::Union(_) => {
            return syn::Error::new_spanned(name, "Codec cannot be derived for a union")
                .to_compile_error();
        }
    };

    quote! {
        impl #generics ::jaic_codec::Encode for #name #types #wheres {
            fn encode(&self, out: &mut ::std::vec::Vec<u8>) {
                #encode
            }
        }

        impl #generics ::jaic_codec::Decode for #name #types #wheres {
            fn decode(input: &mut ::jaic_codec::Reader<'_>) -> Option<Self> {
                #decode
            }
        }
    }
}
