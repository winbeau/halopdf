//! Parsing helpers the derives share.

use proc_macro_crate::{FoundCrate, crate_name};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};
use syn::{Data, DeriveInput, Field, Fields, GenericArgument, PathArguments, Type};

/// The named fields of a struct, or an error naming `derive`.
pub(crate) fn named_fields(input: &DeriveInput, derive: &str) -> syn::Result<Vec<Field>> {
    match &input.data {
        Data::Struct(data) => match &data.fields {
            Fields::Named(fields) => Ok(fields.named.iter().cloned().collect()),
            _ => Err(syn::Error::new_spanned(&input.ident, format!("`#[derive({derive})]` needs a struct with named fields"))),
        },
        _ => Err(syn::Error::new_spanned(&input.ident, format!("`#[derive({derive})]` needs a struct"))),
    }
}

/// The named fields of a struct, none for a unit struct, or an error naming `derive`.
pub(crate) fn fields_or_unit(input: &DeriveInput, derive: &str) -> syn::Result<Vec<Field>> {
    match &input.data {
        Data::Struct(data) if matches!(data.fields, Fields::Unit) => Ok(Vec::new()),
        _ => named_fields(input, derive),
    }
}

/// `T` of `Wrapper<T>` when `ty` is a path whose last segment is `wrapper` with one type argument.
pub(crate) fn wrapped<'a>(ty: &'a Type, wrapper: &str) -> Option<&'a Type> {
    let Type::Path(path) = ty else { return None };
    let segment = path.path.segments.last()?;
    if segment.ident != wrapper {
        return None;
    }
    let PathArguments::AngleBracketed(arguments) = &segment.arguments else { return None };
    match arguments.args.first()? {
        GenericArgument::Type(inner) if arguments.args.len() == 1 => Some(inner),
        _ => None,
    }
}

/// Whether `ty` is a path whose last segment is `name`.
pub(crate) fn is_named(ty: &Type, name: &str) -> bool {
    matches!(ty, Type::Path(path) if path.qself.is_none() && path.path.segments.last().is_some_and(|segment| segment.ident == name))
}

/// The path of the framework crate (`halopdf-ui-contract`) as the crate being compiled reaches it.
///
/// The interface depends on `halopdf-ui`, which re-exports it. The component crates reach it as `::halopdf_ui` too: each
/// declares that name (`extern crate self as halopdf_ui` in the crates that re-export it, an `extern crate` alias in the
/// others). A renamed dependency is reached by its own name. With neither crate, `::halopdf_ui` is used so the error
/// names it.
pub(crate) fn ui_crate() -> TokenStream {
    match crate_name("halopdf-ui-contract") {
        Ok(FoundCrate::Name(name)) if name != "halopdf_ui_contract" => {
            let name = format_ident!("{name}");
            quote!(::#name)
        }
        _ => quote!(::halopdf_ui),
    }
}
