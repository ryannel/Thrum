use proc_macro2::TokenStream;
use quote::quote;
use syn::{DeriveInput, LitInt, Path, Type, spanned::Spanned};

pub(super) fn expand(input: &DeriveInput) -> syn::Result<TokenStream> {
    let name = &input.ident;
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new(
            input.generics.span(),
            "Save needs a concrete type",
        ));
    }
    let mut version = 1_u32;
    let mut max_kib = 64_usize;
    let mut from = None;
    let mut validate = None;
    for attr in input.attrs.iter().filter(|a| a.path().is_ident("save")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("version") {
                version = meta.value()?.parse::<LitInt>()?.base10_parse()?;
            } else if meta.path.is_ident("max_kib") {
                max_kib = meta.value()?.parse::<LitInt>()?.base10_parse()?;
            } else if meta.path.is_ident("from") && from.is_none() {
                from = Some(meta.value()?.parse::<Type>()?);
            } else if meta.path.is_ident("validate") && validate.is_none() {
                validate = Some(meta.value()?.parse::<Path>()?);
            } else {
                return Err(meta.error("expected version, max_kib, from or validate"));
            }
            Ok(())
        })?;
    }
    if version == 0 || max_kib == 0 || max_kib > 65_536 {
        return Err(syn::Error::new(
            name.span(),
            "Save needs a positive version and max_kib in 1..=65536",
        ));
    }
    let max = max_kib * 1024;
    let previous = from.as_ref().map(|old| {
        quote! {
            assert!(<#old as ::thrum::SaveType>::VERSION < #version, "Save versions must increase");
        }
    });
    let convert = from.as_ref().map_or_else(
        || {
            quote!(Err(::thrum::Error::invalid(
                stringify!(#name),
                "no conversion for that save version and layout",
            )))
        },
        |old| {
            quote!(<#old as ::thrum::SaveType>::__decode(header, bytes, reader)
                .map(<Self as ::core::convert::From<#old>>::from))
        },
    );
    let validate = validate.map_or_else(|| quote!(Ok(())), |f| quote!(#f(self)));
    let (data, [layout, former], write, read, check, columns, kept) = codec(input)?;
    Ok(quote! {
        #data
        const _: () = { #previous };
        impl ::thrum::SaveType for #name {
            const VERSION: u32 = #version;
            const MAX_BYTES: usize = #max;
            const LAYOUT: u128 = #layout;
            const FORMER_LAYOUT: u128 = #former;
            fn __validate(&self) -> ::thrum::Result { #validate }

            fn __decode(
                header: ::thrum::__derive::SaveHeader,
                bytes: &[u8],
                reader: &mut ::thrum::__derive::DataReader<'_, '_>,
            ) -> ::thrum::Result<Self> {
                if header.version == #version {
                    ::thrum::__derive::read_saved::<Self>(header, bytes, reader, |reader| #read)
                } else {
                    #convert
                }
            }

            fn __write(&self, writer: &mut ::thrum::__derive::DataWriter<'_, '_>) -> ::thrum::Result { #write }

            fn __check(&self, check: &::thrum::__derive::SaveCheck<'_>) -> ::thrum::Result { #check }

            #columns
            #kept
        }
    })
}

type Codec = (
    TokenStream,
    [TokenStream; 2],
    TokenStream,
    TokenStream,
    TokenStream,
    TokenStream,
    TokenStream,
);

fn codec(input: &DeriveInput) -> syn::Result<Codec> {
    let name = &input.ident;
    // The slot names what is saved, not the type that saves it, so that type can be renamed and moved.
    let shape = super::saved_shape(input)?;
    let types = super::saved_types(input);
    if let syn::Data::Struct(value) = &input.data
        && value.fields.iter().any(|field| is_kept(&field.ty))
    {
        let fields = &value.fields;
        let members = super::members(fields);
        let mut schemas = Vec::new();
        let mut former = Vec::new();
        let mut write = TokenStream::new();
        let mut read = Vec::new();
        let mut check = TokenStream::new();
        let mut columns = TokenStream::new();
        let mut kept = TokenStream::new();
        for (field, member) in fields.iter().zip(&members) {
            let ty = &field.ty;
            if is_kept(ty) {
                schemas.push(quote!(<#ty>::__LAYOUT));
                former.push(quote!(<#ty>::__FORMER_LAYOUT));
                write.extend(quote!(self.#member.__write(stringify!(#member), writer)?;));
                read.push(quote!(<#ty>::__read(stringify!(#member), reader)?));
                check.extend(quote!(self.#member.__check(stringify!(#member), check)?;));
                columns.extend(quote!(<#ty>::__columns(columns);));
                kept.extend(quote!(self.#member.__prepare(stringify!(#member), out)?;));
            } else {
                schemas.push(quote!(<#ty as ::thrum::Data>::SAVED_ID));
                former.push(quote!(<#ty as ::thrum::Data>::SCHEMA_ID));
                write.extend(quote!(::thrum::Data::write(&self.#member, writer);));
                read.push(
                    quote!(::thrum::__derive::read_save_data::<#ty>(reader, stringify!(#member))?),
                );
                check.extend(quote!(check.data(stringify!(#member), &self.#member)?;));
            }
        }
        let decoded = super::construct(quote!(Self), fields, &members, read.into_iter());
        let (traits, _) =
            super::value_traits(name, false, &input.generics, &[(quote!(Self), fields)]);
        Ok((
            traits,
            [
                quote!(::thrum::__derive::schema_id(#shape, &[#(#schemas),*])),
                quote!(::thrum::__derive::schema_id(concat!(module_path!(), "::", stringify!(#name), stringify!(#fields)), &[#(#former),*])),
            ],
            quote!({ #write Ok(()) }),
            quote!(Ok(#decoded)),
            quote!({ #check Ok(()) }),
            quote!(fn __kept_columns(columns: &mut Vec<::thrum::__derive::Column>) { #columns }),
            quote!(fn __kept(&self, out: &mut ::thrum::__derive::Respawn) -> ::thrum::Result { #kept Ok(()) }),
        ))
    } else {
        Ok((
            super::expand_data(input, Some("Resource"))?,
            [
                quote!(::thrum::__derive::schema_id(#shape, &[#(<#types as ::thrum::Data>::SAVED_ID),*])),
                quote!(<Self as ::thrum::Data>::SCHEMA_ID),
            ],
            quote!({
                ::thrum::Data::write(self, writer);
                Ok(())
            }),
            quote!(::thrum::__derive::read_save_data::<Self>(
                reader,
                stringify!(#name)
            )),
            quote!(check.data(stringify!(#name), self)),
            TokenStream::new(),
            TokenStream::new(),
        ))
    }
}

fn is_kept(ty: &Type) -> bool {
    matches!(ty, Type::Path(path) if path.path.segments.last().is_some_and(|segment| segment.ident == "Kept"))
}
