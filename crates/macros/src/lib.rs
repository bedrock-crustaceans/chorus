use proc_macro::TokenStream;
use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, Fields, LitStr, parse_macro_input};

#[proc_macro_derive(CommandArgs, attributes(literal, name))]
pub fn derive_command_args(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    match expand(&input) {
        Ok(tokens) => tokens.into(),
        Err(error) => error.to_compile_error().into(),
    }
}

fn string_attribute(attributes: &[Attribute], name: &str) -> syn::Result<Option<String>> {
    attributes
        .iter()
        .find(|attribute| attribute.path().is_ident(name))
        .map(|attribute| attribute.parse_args::<LitStr>().map(|value| value.value()))
        .transpose()
}

struct Overload {
    parameters: Tokens,
    construct: Tokens,
}

fn overload(path: Tokens, fields: &Fields, leading: Option<String>) -> syn::Result<Overload> {
    let mut parameters = Vec::new();
    if let Some(word) = leading {
        parameters.push(quote! { parameters.push(::chorus::command::parameter::CommandParameter::literal(#word)); });
    }
    let mut values = Vec::new();
    for (index, field) in fields.iter().enumerate() {
        let ty = &field.ty;
        let name = match string_attribute(&field.attrs, "name")? {
            Some(name) => name,
            None => field
                .ident
                .as_ref()
                .map_or_else(|| format!("arg{index}"), |ident| ident.to_string().trim_start_matches("r#").to_owned()),
        };
        let literal = string_attribute(&field.attrs, "literal")?;
        let push_literal = literal.map(|word| {
            quote! {
                let mut literal = ::chorus::command::parameter::CommandParameter::literal(#word);
                literal.optional = parameter.optional;
                parameters.push(literal);
            }
        });
        parameters.push(quote! {
            let parameter = <#ty as ::chorus::command::args::CommandArgument>::parameter(#name);
            #push_literal
            parameters.push(parameter);
        });
        let value = quote! {
            <#ty as ::chorus::command::args::CommandArgument>::extract(args, #name).ok_or_else(|| ::std::format!("missing argument {}", #name))?
        };
        values.push(match &field.ident {
            Some(ident) => quote! { #ident: #value },
            None => value,
        });
    }
    let construct = match fields {
        Fields::Named(_) => quote! { #path { #(#values),* } },
        Fields::Unnamed(_) => quote! { #path ( #(#values),* ) },
        Fields::Unit => quote! { #path },
    };
    Ok(Overload {
        parameters: quote! {{
            let mut parameters = ::std::vec::Vec::new();
            #(#parameters)*
            ::chorus::command::parameter::CommandOverload::owned(parameters)
        }},
        construct,
    })
}

fn expand(input: &DeriveInput) -> syn::Result<Tokens> {
    let ident = &input.ident;
    let overloads = match &input.data {
        Data::Struct(data) => vec![overload(quote! { Self }, &data.fields, string_attribute(&input.attrs, "literal")?)?],
        Data::Enum(data) => data
            .variants
            .iter()
            .map(|variant| {
                let name = &variant.ident;
                let leading = match string_attribute(&variant.attrs, "literal")? {
                    Some(word) => Some(word),
                    None if matches!(variant.fields, Fields::Unit) => Some(name.to_string().to_lowercase()),
                    None => None,
                };
                overload(quote! { Self::#name }, &variant.fields, leading)
            })
            .collect::<syn::Result<_>>()?,
        Data::Union(data) => return Err(syn::Error::new(data.union_token.span, "CommandArgs cannot be derived for a union")),
    };
    let parameters = overloads.iter().map(|overload| &overload.parameters);
    let arms = overloads.iter().enumerate().map(|(index, overload)| {
        let construct = &overload.construct;
        quote! { #index => ::std::result::Result::Ok(#construct), }
    });
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        impl #impl_generics ::chorus::command::args::CommandArgs for #ident #ty_generics #where_clause {
            fn overloads() -> ::std::vec::Vec<::chorus::command::parameter::CommandOverload> {
                ::std::vec![#(#parameters),*]
            }

            fn from_parsed(args: &::chorus::command::args::ParsedArgs) -> ::std::result::Result<Self, ::std::string::String> {
                match args.overload() {
                    #(#arms)*
                    other => ::std::result::Result::Err(::std::format!("unknown overload {other}")),
                }
            }
        }
    })
}
