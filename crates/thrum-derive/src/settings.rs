use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Data, DeriveInput, Expr, Fields, Token, parse::Parse, spanned::Spanned};

struct Slider {
    low: Tokens,
    high: Tokens,
    value: Expr,
}

impl Parse for Slider {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let low = number(input)?;
        input.parse::<Token![..=]>()?;
        let high = number(input)?;
        let mut value = None;
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let expression = input.parse()?;
            if key == "default" {
                if value.replace(expression).is_some() {
                    return Err(syn::Error::new(
                        key.span(),
                        "one slider default is required",
                    ));
                }
            } else if key != "label" && key != "step" && key != "unit" {
                return Err(syn::Error::new(
                    key.span(),
                    "expected default, label, step or unit",
                ));
            }
        }
        let value = value.ok_or_else(|| input.error("a slider needs a default"))?;
        Ok(Self { low, high, value })
    }
}

fn number(input: syn::parse::ParseStream<'_>) -> syn::Result<Tokens> {
    let minus = input.parse::<Option<Token![-]>>()?;
    match input.parse::<syn::Lit>()? {
        lit @ (syn::Lit::Int(_) | syn::Lit::Float(_)) => Ok(quote!(#minus #lit)),
        other => Err(syn::Error::new(other.span(), "expected a slider number")),
    }
}

pub(super) fn expand(input: &DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new(input.span(), "Settings requires a struct"));
    };
    let Fields::Named(fields) = &data.fields else {
        return Err(syn::Error::new(
            input.span(),
            "Settings requires named fields",
        ));
    };
    let mut defaults = Vec::new();
    let mut checks = Vec::new();
    for field in &fields.named {
        let key = field.ident.as_ref().expect("named setting");
        let label = key.to_string();
        if let Some(slider) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("slider"))
        {
            let Slider { low, high, value } = slider.parse_args()?;
            defaults.push(quote!(#key: ::thrum::Num::from(#value)));
            checks.push(quote! {
                if !(::thrum::Num::from(#low)..=::thrum::Num::from(#high)).contains(&self.#key) {
                    return Err(::thrum::Error::invalid(#label, "value outside its slider range"));
                }
            });
        } else if let Some(toggle) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("toggle"))
        {
            let mut default = quote!(false);
            if !matches!(toggle.meta, syn::Meta::Path(_)) {
                toggle.parse_nested_meta(|meta| {
                    if meta.path.is_ident("default") {
                        let value = meta.value()?.parse::<syn::LitBool>()?;
                        default = quote!(#value);
                        Ok(())
                    } else if meta.path.is_ident("label") {
                        drop(meta.value()?.parse::<syn::LitStr>()?);
                        Ok(())
                    } else {
                        Err(meta.error("expected default or label"))
                    }
                })?;
            }
            defaults.push(quote!(#key: #default));
        } else if field
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("readout"))
        {
            defaults.push(quote!(#key: ::core::default::Default::default()));
        } else {
            return Err(syn::Error::new(
                field.span(),
                "a setting needs #[slider], #[toggle] or #[readout]",
            ));
        }
    }
    let data = super::expand_data(input, Some("Resource"))?;
    let (generics, args, where_clause) = input.generics.split_for_impl();
    Ok(quote! {
        #data
        impl #generics ::core::default::Default for #name #args #where_clause {
            fn default() -> Self { Self { #(#defaults,)* } }
        }
        impl #generics ::thrum::Settings for #name #args #where_clause {
            fn validate(&self) -> ::thrum::Result {
                #(#checks)*
                Ok(())
            }
        }
    })
}
