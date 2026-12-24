use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Data, DeriveInput, Expr, Fields, Token, parse::Parse, spanned::Spanned};

struct Slider {
    low: Tokens,
    high: Tokens,
    value: Expr,
    label: Option<Expr>,
    step: Option<Expr>,
    unit: Option<Expr>,
}

impl Parse for Slider {
    fn parse(input: syn::parse::ParseStream<'_>) -> syn::Result<Self> {
        let low = number(input)?;
        input.parse::<Token![..=]>()?;
        let high = number(input)?;
        let mut value = None;
        let mut label = None;
        let mut step = None;
        let mut unit = None;
        while !input.is_empty() {
            input.parse::<Token![,]>()?;
            if input.is_empty() {
                break;
            }
            let key: syn::Ident = input.parse()?;
            input.parse::<Token![=]>()?;
            let expression = input.parse()?;
            let target = match key.to_string().as_str() {
                "default" => &mut value,
                "label" => &mut label,
                "step" => &mut step,
                "unit" => &mut unit,
                _ => {
                    return Err(syn::Error::new(
                        key.span(),
                        "expected default, label, step or unit",
                    ));
                }
            };
            if target.replace(expression).is_some() {
                return Err(syn::Error::new(
                    key.span(),
                    "setting option was declared twice",
                ));
            }
        }
        let value = value.ok_or_else(|| input.error("a slider needs a default"))?;
        Ok(Self {
            low,
            high,
            value,
            label,
            step,
            unit,
        })
    }
}

fn number(input: syn::parse::ParseStream<'_>) -> syn::Result<Tokens> {
    let minus = input.parse::<Option<Token![-]>>()?;
    match input.parse::<syn::Lit>()? {
        lit @ (syn::Lit::Int(_) | syn::Lit::Float(_)) => Ok(quote!(#minus #lit)),
        other => Err(syn::Error::new(other.span(), "expected a slider number")),
    }
}

/// What `(default = .., label = "..")` gives, each of which may be left out.
fn default_and_label<T: Parse>(attr: &syn::Attribute) -> syn::Result<(Option<T>, Option<String>)> {
    let (mut default, mut label) = (None, None);
    if !matches!(attr.meta, syn::Meta::Path(_)) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                default = Some(meta.value()?.parse()?);
                Ok(())
            } else if meta.path.is_ident("label") {
                label = Some(meta.value()?.parse::<syn::LitStr>()?.value());
                Ok(())
            } else {
                Err(meta.error("expected default or label"))
            }
        })?;
    }
    Ok((default, label))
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
    let mut controls = Vec::new();
    let mut replacements = Vec::new();
    let mut readouts = Vec::new();
    let mut local_only = false;
    for field in &fields.named {
        let key = field.ident.as_ref().expect("named setting");
        let label = key.to_string();
        let said = super::choice::words(&label);
        if let Some(slider) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("slider"))
        {
            let Slider {
                low,
                high,
                value,
                label: caption,
                step,
                unit,
            } = slider.parse_args()?;
            let ty = &field.ty;
            local_only |= matches!(ty, syn::Type::Path(path) if path.path.segments.last().is_some_and(|part| part.ident == "f32"));
            let caption = caption.map_or_else(|| quote!(#said), |value| quote!(#value));
            let step = step.map_or_else(|| quote!(0.0), |value| quote!(#value as f32));
            let unit = unit.map_or_else(|| quote!(""), |value| quote!(#value));
            let range = quote!((#low as f32)..=(#high as f32));
            let to_float = quote!(<#ty as ::thrum::__derive::SliderField>::to_float(self.#key));
            let from_float = quote!(<#ty as ::thrum::__derive::SliderField>::from_float);
            defaults.push(quote!(#key: #from_float(#value as f32)));
            checks.push(quote! {
                if !(#range).contains(&#to_float) {
                    return Err(::thrum::Error::invalid(#label, "value outside its slider range"));
                }
            });
            controls.push(quote! {
                panel.slider(&format!("{group}.{}", #label), #caption, #range, #to_float, #step, #unit)?;
            });
            replacements.push(quote! {
                (#label, ::thrum::__derive::SettingValue::Number(value)) => self.#key = #from_float(value),
            });
        } else if let Some(toggle) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("toggle"))
        {
            let (default, caption) = default_and_label::<syn::LitBool>(toggle)?;
            let default = default.map_or_else(|| quote!(false), |value| quote!(#value));
            let caption = caption.unwrap_or(said);
            defaults.push(quote!(#key: #default));
            controls.push(quote! {
                panel.toggle(&format!("{group}.{}", #label), #caption, self.#key)?;
            });
            replacements.push(quote! {
                (#label, ::thrum::__derive::SettingValue::Toggle(value)) => self.#key = value,
            });
        } else if let Some(choice) = field
            .attrs
            .iter()
            .find(|attr| attr.path().is_ident("choice"))
        {
            let ty = &field.ty;
            let (default, caption) = default_and_label::<Expr>(choice)?;
            let default = default.map_or_else(
                || quote!(<#ty as ::core::default::Default>::default()),
                |value| quote!(#value),
            );
            let caption = caption.unwrap_or(said);
            defaults.push(quote!(#key: #default));
            controls.push(quote! {
                panel.choice(&format!("{group}.{}", #label), #caption, &self.#key)?;
            });
            replacements.push(quote! {
                (#label, ::thrum::__derive::SettingValue::Choice(at)) => self.#key = ::thrum::Choice::at(at),
            });
        } else if field
            .attrs
            .iter()
            .any(|attr| attr.path().is_ident("readout"))
        {
            let ty = &field.ty;
            local_only |= matches!(ty, syn::Type::Path(path) if path.path.segments.last().is_some_and(|part| part.ident == "f32"));
            defaults.push(quote!(#key: ::core::default::Default::default()));
            controls.push(quote! {
                panel.stored_readout(&format!("{group}.{}", #label), #said, &self.#key)?;
            });
            readouts.push(quote! {
                (#label, value) => { self.#key = <#ty as ::thrum::__derive::ReadoutField>::from_stored(value)?; Ok(()) },
            });
        } else {
            return Err(syn::Error::new(
                field.span(),
                "a setting needs #[slider], #[toggle], #[choice] or #[readout]",
            ));
        }
    }
    let mut title = super::choice::words(&name.to_string());
    for attr in &input.attrs {
        if attr.path().is_ident("label") {
            title = attr.parse_args::<syn::LitStr>()?.value();
        }
    }
    let (generics, args, where_clause) = input.generics.split_for_impl();
    let data = if local_only {
        let keys = fields.named.iter().filter_map(|field| field.ident.as_ref());
        let compared = keys.clone();
        quote! {
            impl #generics ::core::clone::Clone for #name #args #where_clause {
                fn clone(&self) -> Self {
                    Self { #(#keys: ::core::clone::Clone::clone(&self.#keys),)* }
                }
            }
            impl #generics ::core::cmp::PartialEq for #name #args #where_clause {
                fn eq(&self, other: &Self) -> bool {
                    true #(&& self.#compared == other.#compared)*
                }
            }
        }
    } else {
        let mut layout = input.clone();
        if let Data::Struct(data) = &mut layout.data
            && let Fields::Named(named) = &mut data.fields
        {
            for field in &mut named.named {
                field.attrs.retain(|attr| {
                    !attr.path().is_ident("slider")
                        && !attr.path().is_ident("toggle")
                        && !attr.path().is_ident("choice")
                        && !attr.path().is_ident("readout")
                        && !attr.path().is_ident("doc")
                });
            }
        }
        let data = super::expand_data(&layout, Some("Resource"))?;
        quote! {
            #data
            impl #generics ::thrum::Settings for #name #args #where_clause {}
        }
    };
    let restore = if readouts.is_empty() {
        quote! { Err(::thrum::Error::invalid(field, "no readout with that name")) }
    } else {
        quote! {
            match (field, _value) {
                #(#readouts)*
                _ => Err(::thrum::Error::invalid(field, "no readout with that name")),
            }
        }
    };
    Ok(quote! {
        #data
        impl #generics ::core::default::Default for #name #args #where_clause {
            fn default() -> Self { Self { #(#defaults,)* } }
        }
        impl #generics ::thrum::__derive::SettingFields for #name #args #where_clause {
            const TITLE: &'static str = #title;

            fn declare(&self, group: &str, panel: &mut ::thrum::__derive::Panel) -> ::thrum::Result {
                #(#controls)*
                Ok(())
            }

            fn set_field(&mut self, field: &str, value: ::thrum::__derive::SettingValue) -> ::thrum::Result {
                match (field, value) {
                    #(#replacements)*
                    _ => return Err(::thrum::Error::invalid(field, "no writable setting of that type")),
                }
                ::thrum::__derive::SettingFields::validate_fields(self)
            }

            fn restore_readout(&mut self, field: &str, _value: &::thrum::__derive::StoredReadout) -> ::thrum::Result {
                #restore
            }

            fn validate_fields(&self) -> ::thrum::Result {
                #(#checks)*
                Ok(())
            }
        }
    })
}
