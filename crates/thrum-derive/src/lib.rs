//! An internal part of [Thrum](https://github.com/ryannel/Thrum), not a standalone API.
//!
//! Game SDK derives for portable, named world data.

use proc_macro::TokenStream;
use proc_macro2::{Ident, TokenStream as Tokens};
use quote::{format_ident, quote};
use syn::{
    Data, DeriveInput, Fields, Member, ext::IdentExt as _, parse_macro_input, spanned::Spanned,
};

mod bindings;
mod looks;
mod rules_dependency;
mod rules_sources;
mod save;

/// Resolve a rules dependency to its unambiguous library target during compilation.
#[doc(hidden)]
#[proc_macro]
pub fn rules_dependency(input: TokenStream) -> TokenStream {
    let alias = parse_macro_input!(input as Ident);
    rules_dependency::resolve(&alias)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The input sources a binding can name, as `[(family, [name, ..]), ..]`, for the SDK's own check of them.
#[doc(hidden)]
#[proc_macro]
pub fn input_sources(_: TokenStream) -> TokenStream {
    let families = bindings::SOURCES
        .iter()
        .map(|(family, names)| quote!((#family, &[#(#names),*])));
    quote!([#(#families),*]).into()
}

/// Fingerprint the local rules module in the compiled game.
#[doc(hidden)]
#[proc_macro]
pub fn rules_sources(input: TokenStream) -> TokenStream {
    let module = parse_macro_input!(input as Ident);
    rules_sources::local(&module).into()
}

/// Declare portable world data.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it. An enum of plain
/// names is also a `Choice` a player can make, whose words `#[label("..")]` on a name replaces.
#[proc_macro_derive(Data, attributes(data, label))]
pub fn data(input: TokenStream) -> TokenStream {
    derive_data(input, None)
}

/// Declare data attached to an entity.
///
/// It brings `Clone`, `Copy`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Component)]
pub fn component(input: TokenStream) -> TokenStream {
    derive_data(input, Some("Component"))
}

/// Declare data shared across rules.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Resource)]
pub fn resource(input: TokenStream) -> TokenStream {
    derive_data(input, Some("Resource"))
}

/// Declare versioned data kept in a slot.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Save, attributes(save))]
pub fn save(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    save::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Declare data sent to later rules of a tick.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Event)]
pub fn event(input: TokenStream) -> TokenStream {
    derive_data(input, Some("Event"))
}

/// Declare a message sent once by a screen.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Command)]
pub fn command(input: TokenStream) -> TokenStream {
    derive_data(input, Some("Command"))
}

/// Declare the data a scene is entered with.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
#[proc_macro_derive(Scene)]
pub fn scene(input: TokenStream) -> TokenStream {
    derive_data(input, Some("SceneType"))
}

/// Declare the phases of a scene.
///
/// It brings `Clone`, `PartialEq` and `Debug`, so derive none of them beside it.
/// Every variant without fields is a phase of any scene that starts in one of them.
#[proc_macro_derive(Phase)]
pub fn phase(input: TokenStream) -> TokenStream {
    derive_data(input, Some("PhaseType"))
}

/// Declare a map of shared actions.
#[proc_macro_derive(Actions, attributes(aim, bind, context, hold, label, sent, zoom))]
pub fn actions(input: TokenStream) -> TokenStream {
    derive_actions(input, true)
}

/// Declare a map of actions read by the local screen.
#[proc_macro_derive(LocalActions, attributes(aim, bind, context, hold, label, sent, zoom))]
pub fn local_actions(input: TokenStream) -> TokenStream {
    derive_actions(input, false)
}

fn derive_actions(input: TokenStream, shared: bool) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_actions(&input, shared)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// An action map's named fields, or the T0231 error for any other shape.
fn action_fields(input: &DeriveInput) -> syn::Result<&syn::FieldsNamed> {
    let shape_error = || {
        syn::Error::new(
            input.ident.span(),
            "T0231: use a struct with named action fields",
        )
    };
    let Data::Struct(shape) = &input.data else {
        return Err(shape_error());
    };
    let Fields::Named(fields) = &shape.fields else {
        return Err(shape_error());
    };
    if !input.generics.params.is_empty() {
        return Err(syn::Error::new(
            input.generics.span(),
            "T0231: use concrete field types in an action map",
        ));
    }
    Ok(fields)
}

/// The input context an action map names, or the one its kind starts in.
fn context(input: &DeriveInput, shared: bool) -> syn::Result<Tokens> {
    let context = input
        .attrs
        .iter()
        .find(|attr| attr.path().is_ident("context"))
        .map(syn::Attribute::parse_args::<syn::Expr>)
        .transpose()?;
    Ok(match context {
        Some(context) => quote!(Some(#context)),
        None if shared => quote!(Some(::thrum::InputContext::PLAY)),
        None => quote!(None),
    })
}

/// What a player reads for an action in a menu of controls, and whether it is a button that does its
/// work for as long as it is held.
fn action_words(map: &Ident, field: &syn::Field) -> syn::Result<(String, bool)> {
    let name = field.ident.as_ref().expect("named field");
    let mut label = choice::words(&name.to_string());
    let mut holds = false;
    for attr in &field.attrs {
        if attr.path().is_ident("label") {
            label = attr.parse_args::<syn::LitStr>()?.value();
        } else if attr.path().is_ident("hold") {
            attr.meta.require_path_only()?;
            let ty = &field.ty;
            let written = quote!(#ty).to_string();
            if written.rsplit("::").next().map(str::trim) != Some("Button") {
                return Err(syn::Error::new(
                    field.ty.span(),
                    format!("T0231: {map}::{name} is not a Button, and only a button is held"),
                ));
            }
            holds = true;
        }
    }
    Ok((label, holds))
}

/// The constant that names one action, such as `Walk::JUMP`.
fn action_constant(field: &syn::Field, name: &Ident) -> Tokens {
    let constant = format_ident!(
        "{}",
        name.to_string().trim_start_matches("r#").to_uppercase()
    );
    let (visibility, ty) = (&field.vis, &field.ty);
    quote! {
        #[doc = "The typed name of this action."]
        #visibility const #constant: ::thrum::Action<Self, #ty> =
            ::thrum::Action::new(|map| &mut map.#name);
    }
}

/// What one action takes in a recorded frame: its name, the identity of its value, its axis bits and
/// its action bytes.
fn slot(field: &syn::Field, sent: bool) -> Tokens {
    let (name, ty) = (&field.ident, &field.ty);
    let size = if sent {
        quote!(0, <#ty as ::thrum::Data>::MAX_ENCODED_BYTES)
    } else {
        quote! {
            <#ty as ::thrum::__derive::ActionField>::AXIS_BITS,
            <#ty as ::thrum::__derive::ActionField>::ACTION_BYTES
        }
    };
    quote!((stringify!(#name), <#ty as ::thrum::Data>::SCHEMA_ID, #size))
}

/// What binds an action, and what a player's menu calls it.
fn field_binding(
    field: &syn::Field,
    sources: &[String],
    [aim, zoom]: [&Tokens; 2],
    (label, holds): (String, bool),
) -> Tokens {
    let (name, ty) = (&field.ident, &field.ty);
    quote! {
        ::thrum::__derive::FieldBinding {
            name: stringify!(#name),
            offset: ::core::mem::offset_of!(Self, #name),
            bindings: &[#(#sources),*],
            aim: if <#ty as ::thrum::__derive::BoundField>::AIMS { Some(#aim) } else { None },
            zoom: if <#ty as ::thrum::__derive::BoundField>::KIND == 64 { Some(#zoom) } else { None },
            kind: <#ty as ::thrum::__derive::BoundField>::KIND,
            label: #label,
            holds: #holds,
        }
    }
}

fn expand_actions(input: &DeriveInput, shared: bool) -> syn::Result<Tokens> {
    let name = &input.ident;
    let fields = action_fields(input)?;
    let mut constants = Vec::new();
    let mut defaults = Vec::new();
    let mut axis_bits = Vec::new();
    let mut action_bytes = Vec::new();
    let (mut action_fields, mut action_slots) = (Vec::new(), Vec::new());
    let (mut sent_fields, mut sent_slots) = (Vec::new(), Vec::new());
    let mut wire_roles = Vec::new();
    let mut field_bindings = Vec::new();
    let mut dev_bindings = Vec::new();
    let mut dev_kinds = Vec::new();
    let mut touch_controls = Vec::new();
    let mut field_table = Vec::new();
    let mut mouse_look = false;
    let mut looks = looks::Looks::new(name);
    let mut look_fields = Vec::new();
    let (mut limits, mut zoom_limits) = (Vec::new(), Vec::new());
    let context = context(input, shared)?;
    for field in &fields.named {
        let field_name = field.ident.as_ref().expect("named field");
        let ty = &field.ty;
        let binding = field.attrs.iter().find(|attr| attr.path().is_ident("bind"));
        let sent = field.attrs.iter().any(|attr| attr.path().is_ident("sent"));
        if binding.is_none() && !sent {
            return Err(syn::Error::new(
                field_name.span(),
                format!(
                    "T0231: action {name}::{field_name} has no input source. Add #[bind(..)] or #[sent]."
                ),
            ));
        }
        let aim = looks::limits(name, field, sent)?;
        let zoom = looks::zoom_limits(name, field, sent)?;
        if let Some(bindings) = binding.filter(|_| !sent) {
            let arguments = bindings.parse_args_with(
                syn::punctuated::Punctuated::<syn::Expr, syn::Token![,]>::parse_terminated,
            )?;
            let arguments: Vec<_> = arguments.iter().collect();
            let sources = arguments
                .iter()
                .map(|argument| bindings::spelled(argument))
                .collect::<syn::Result<Vec<_>>>()?;
            mouse_look |= sources
                .iter()
                .any(|source| source.starts_with("Mouse::look") || source == "Pointer::LOOK");
            looks.field(field, &arguments, &sources);
            look_fields.push(field_name);
            for argument in &arguments {
                if let Some(binding) = touch_binding_tokens(argument) {
                    touch_controls.push(binding);
                }
            }
            dev_kinds.push(quote! {
                (stringify!(#field_name), <#ty as ::thrum::__derive::ActionField>::DEV_KIND)
            });
            dev_bindings.push(dev_binding(field_name, &sources));
            field_bindings.push(quote! {
                input.sample_field::<Self, _>(
                    &mut self.#field_name,
                    stringify!(#field_name),
                    &[#(#sources),*],
                );
            });
            field_table.push(field_binding(
                field,
                &sources,
                [&aim, &zoom],
                action_words(name, field)?,
            ));
        }
        constants.push(action_constant(field, field_name));
        defaults.push(quote!(#field_name: ::core::default::Default::default()));
        wire_roles.push(u128::from(sent));
        if sent {
            action_bytes.push(quote!(<#ty as ::thrum::Data>::MAX_ENCODED_BYTES));
            sent_slots.push(slot(field, sent));
            sent_fields.push(field_name);
        } else {
            axis_bits.push(quote!(<#ty as ::thrum::__derive::ActionField>::AXIS_BITS));
            action_bytes.push(quote!(<#ty as ::thrum::__derive::ActionField>::ACTION_BYTES));
            action_slots.push(slot(field, sent));
            action_fields.push(field_name);
            limits.push(aim);
            zoom_limits.push(zoom);
        }
    }
    let (edit, device) = if dev_bindings.is_empty() {
        (format_ident!("_edit"), format_ident!("_device"))
    } else {
        (format_ident!("edit"), format_ident!("device"))
    };
    let implementation = if shared {
        quote! {
            impl ::thrum::Actions for #name {
                const WIRE_SCHEMA: u128 = ::thrum::__derive::schema_id(
                    "action wire", &[<Self as ::thrum::Data>::SCHEMA_ID, #(#wire_roles),*],
                );
                const AXIS_BITS: usize = 0_usize #(.saturating_add(#axis_bits))*;
                const ACTION_BYTES: usize = 0_usize #(.saturating_add(#action_bytes))*;
                const SLOTS: &'static [(&'static str, u128, usize, usize)] =
                    &[#(#action_slots,)* #(#sent_slots),*];

                ::thrum::__derive::dev_fields! {
                    fn dev_kinds() -> &'static [(&'static str, &'static str)] {
                        &[#(#dev_kinds),*]
                    }

                    fn dev_control(
                        &mut self,
                        field: &str,
                        #edit: &::thrum::__derive::ActionEdit,
                        #device: Option<&::thrum::__derive::DeviceInput<'_>>,
                    ) -> ::thrum::Result<::thrum::__derive::ActionEdit> {
                        match field {
                            #(#dev_bindings)*
                            _ => Err(::thrum::Error::invalid(field, "no input action by that name")),
                        }
                    }
                }
                fn pack(&self, output: &mut ::thrum::__derive::InputCursor<'_>) {
                    #(::thrum::__derive::ActionField::pack(&self.#action_fields, output);)*
                    #(output.put_sent(&self.#sent_fields);)*
                }
                fn unpack(&mut self, input: &mut ::thrum::__derive::InputCursor<'_>) {
                    #(::thrum::__derive::ActionField::unpack(&mut self.#action_fields, input);)*
                    #(self.#sent_fields = input.take_sent();)*
                }
                fn admit(&mut self, sample: &Self, last: &mut Self, admission: ::thrum::__derive::InputAdmission) {
                    #(::thrum::__derive::ActionField::admit(&mut self.#action_fields, &sample.#action_fields, &mut last.#action_fields, admission);)*
                    #(::thrum::__derive::ActionField::limit(&mut self.#action_fields, #limits);)*
                    #(::thrum::__derive::ActionField::limit_zoom(&mut self.#action_fields, #zoom_limits);)*
                    if matches!(admission, ::thrum::__derive::InputAdmission::Sample | ::thrum::__derive::InputAdmission::Bot) {
                        #(::core::clone::Clone::clone_from(&mut self.#sent_fields, &sample.#sent_fields);)*
                    }
                }
                fn finish_sample(&mut self) {
                    #(::thrum::__derive::ActionField::finish_sample(&mut self.#action_fields);)*
                }
                fn resume_sample(&mut self, admitted: &Self, last: &Self) {
                    #(::thrum::__derive::ActionField::resume_sample(&mut self.#action_fields, &admitted.#action_fields, &last.#action_fields);)*
                    #(::core::clone::Clone::clone_from(&mut self.#sent_fields, &admitted.#sent_fields);)*
                }
                fn combine_controls(&mut self, controls: &Self) {
                    #(::thrum::__derive::ActionField::combine_controls(&mut self.#action_fields, &controls.#action_fields);)*
                }
                fn changed_by_a_press(&self) -> bool {
                    false #(|| ::thrum::__derive::ActionField::changed_by_a_press(&self.#action_fields))*
                }
            }
        }
    } else {
        quote! { impl ::thrum::LocalActions for #name {} }
    };
    let control = shared.then(|| {
        quote! {
            fn describe_control(name: &str, list: &mut ::thrum::__derive::ParameterList) {
                list.control_input::<Self>(name);
            }
            fn read_control(context: &::thrum::__derive::ReadContext<'_>) -> ::thrum::Result<Self> {
                context.control_input::<Self>()
            }
        }
    });
    let data = if shared {
        Some(expand_data_with(input, None, control.as_ref())?)
    } else {
        None
    };
    Ok(quote! {
        #data
        #looks
        #implementation
        impl ::thrum::__derive::ScreenActions for #name {
            const CONTEXT: Option<::thrum::InputContext> = #context;
            const LOCAL: bool = !#shared;
            const MOUSE_LOOK: bool = #mouse_look;
            const TOUCH_CONTROLS: &'static [::thrum::__derive::TouchBinding] = &[#(#touch_controls),*];
            const FIELDS: &'static [::thrum::__derive::FieldBinding] = &[#(#field_table),*];

            fn sample(&mut self, input: &::thrum::__derive::DeviceInput<'_>) {
                #(#field_bindings)*
            }

            fn look(&self, field: &str) -> Option<::thrum::Aim> {
                #(if field == stringify!(#look_fields) {
                    return ::thrum::__derive::BoundField::as_aim(&self.#look_fields);
                })*
                None
            }
        }
        impl #name { #(#constants)* }
        impl ::core::default::Default for #name {
            fn default() -> Self { Self { #(#defaults),* } }
        }
    })
}

/// The arm that lets the agent set one action, and reads its device again where the edit leaves it to.
fn dev_binding(field_name: &Ident, sources: &[String]) -> Tokens {
    quote! {
        stringify!(#field_name) => {
            let edit = ::thrum::__derive::ActionField::dev_control(&mut self.#field_name, edit)?;
            if let Some(input) = device {
                input.restore_field::<Self, _>(
                    &mut self.#field_name,
                    stringify!(#field_name),
                    &[#(#sources),*],
                );
            }
            Ok(edit)
        }
    }
}

fn touch_binding_tokens(expr: &syn::Expr) -> Option<Tokens> {
    let syn::Expr::Call(call) = expr else {
        return None;
    };
    let syn::Expr::Path(path) = &*call.func else {
        return None;
    };
    let segments: Vec<_> = path
        .path
        .segments
        .iter()
        .map(|s| s.ident.to_string())
        .collect();
    let [.., family, name] = segments.as_slice() else {
        return None;
    };
    if family != "Touch" {
        return None;
    }
    match name.as_str() {
        "stick" => Some(quote!(::thrum::__derive::TouchBinding::Stick)),
        "stick_x" => Some(quote!(::thrum::__derive::TouchBinding::StickX)),
        "drag_x" => Some(quote!(::thrum::__derive::TouchBinding::DragX)),
        "tap" => Some(quote!(::thrum::__derive::TouchBinding::Tap)),
        "pinch" => Some(quote!(::thrum::__derive::TouchBinding::Pinch)),
        "look_x" => Some(quote!(::thrum::__derive::TouchBinding::LookX)),
        "look" => Some(quote!(::thrum::__derive::TouchBinding::Look)),
        "button" => {
            let syn::Expr::Lit(syn::ExprLit {
                lit: syn::Lit::Str(label),
                ..
            }) = call.args.first()?
            else {
                return None;
            };
            Some(quote!(::thrum::__derive::TouchBinding::Button(#label)))
        }
        _ => None,
    }
}

/// The name a field is written with in RON, which has no `r#`, or none for one of a tuple.
fn authored_name(field: &syn::Field) -> Tokens {
    field.ident.as_ref().map_or_else(
        || quote!(::core::option::Option::None),
        |name| {
            let name = name.unraw().to_string();
            quote!(::core::option::Option::Some(#name))
        },
    )
}

fn scene_authored(input: &DeriveInput) -> Option<Tokens> {
    let Data::Struct(shape) = &input.data else {
        return None;
    };
    let type_name = &input.ident;
    let members = members(&shape.fields);
    let types = types(&shape.fields);
    let form = content::shape(&shape.fields);
    let owns: Vec<_> = (0..members.len())
        .map(|index| format_ident!("own_{index}"))
        .collect();
    let read =
        members
            .iter()
            .zip(&types)
            .zip(&owns)
            .enumerate()
            .map(|(index, ((member, ty), own))| {
                let field = quote!((&&::thrum::__derive::SceneField::<#ty>::default()));
                match member {
                    Member::Named(name) => {
                        let name = name.unraw().to_string();
                        quote!(#field.named(&fields, #name, #own)?)
                    }
                    Member::Unnamed(_) => quote!(#field.indexed(&fields, #index)?),
                }
            });
    let value = construct(quote!(Self), &shape.fields, &members, read);
    let fields = shape.fields.iter().map(|field| {
        let ty = &field.ty;
        let name = authored_name(field);
        let written = quote!(#ty).to_string().replace(' ', "");
        quote!((&&::thrum::__derive::SceneField::<#ty>::default()).describe(#name, #written))
    });
    // What the scene itself says a field is when nobody does, which a type's own default may not be.
    let own = quote!((&::thrum::__derive::SceneField::<Self>::default()).own());
    let taken =
        matches!(&shape.fields, Fields::Named(fields) if !fields.named.is_empty()).then(|| {
            let whole = construct(
                quote!(Self),
                &shape.fields,
                &members,
                owns.iter().map(|own| quote!(#own)),
            );
            quote! {
                let (#(#owns,)*) = match own {
                    ::core::option::Option::Some(#whole) => {
                        (#(::core::option::Option::Some(#owns),)*)
                    }
                    ::core::option::Option::None => {
                        (#(::core::option::Option::None::<#types>,)*)
                    }
                };
            }
        });
    Some(quote! {
        fn __fields() -> ::std::vec::Vec<::thrum::__derive::AuthoredField> {
            use ::thrum::__derive::{OwnDefault as _, ReadSceneField as _};
            let own = #own.is_some();
            ::std::vec![#(#fields.or(own)),*]
        }


        fn __authored(text: &str) -> ::thrum::Result<Self> {
            use ::thrum::__derive::{OwnDefault as _, ReadSceneField as _};
            let own: ::core::option::Option<Self> = #own;
            if own.is_some() && !text.contains('(') {
                return Ok(own.expect("a value"));
            }
            #taken
            let fields = ::thrum::__derive::ContentInput::new(text).fields(stringify!(#type_name), #form)?;
            fields.check(#form)?;
            Ok(#value)
        }
    })
}

fn derive_data(input: TokenStream, marker: Option<&str>) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    let choice = if marker.is_none() {
        choice::expand(&input)
    } else {
        Ok(Tokens::new())
    };
    expand_data(&input, marker)
        .and_then(|data| choice.map(|choice| quote!(#data #choice)))
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

fn expand_dev_fields(variants: &[(Tokens, &Fields)], has_variants: bool) -> Tokens {
    let read_fields = variants.iter().map(|(path, fields)| {
        let keys = members(fields);
        let values = bindings(fields);
        let pattern = construct(
            path.clone(),
            fields,
            &keys,
            values.iter().map(|value| quote!(#value)),
        );
        let variant = has_variants.then(|| {
            let path: syn::Path = syn::parse2(path.clone()).expect("generated variant path");
            let name = &path.segments.last().expect("variant name").ident;
            quote!((
                "$variant",
                ::thrum::__derive::DevValue::from(stringify!(#name))
            ),)
        });
        let keys = keys.iter();
        quote!(#pattern => ::thrum::__derive::fields_value([
            #variant
            #((stringify!(#keys), ::thrum::Data::dev_read(#values))),*
        ]))
    });
    let pick_fields = variants.iter().map(|(path, fields)| {
        let keys = members(fields);
        let values = bindings(fields);
        let pattern = construct(path.clone(), fields, &keys, values.iter().map(|value| quote!(#value)));
        let variant = has_variants.then(|| {
            let path: syn::Path = syn::parse2(path.clone()).expect("generated variant path");
            let name = &path.segments.last().expect("variant name").ident;
            quote!("$variant" if rest.is_empty() => Ok(::thrum::__derive::DevValue::from(stringify!(#name))),)
        });
        quote!(#pattern => match key.as_str() {
            #variant
            #(stringify!(#keys) => ::thrum::Data::dev_field(#values, rest),)*
            _ => Err(::thrum::__derive::field_unknown(field, &[#(stringify!(#keys)),*])),
        })
    });
    let edit_fields = variants.iter().map(|(path, fields)| {
        let keys = members(fields);
        let values = bindings(fields);
        let pattern = construct(path.clone(), fields, &keys, values.iter().map(|value| quote!(#value)));
        quote!(#pattern => match field.split_first() {
            #(Some((key, rest)) if key == stringify!(#keys) => ::thrum::Data::dev_edit(#values, rest, value),)*
            _ => Err(::thrum::__derive::field_unknown(field, &[#(stringify!(#keys)),*])),
        })
    });
    let decode = variants.iter().map(|(path, fields)| {
        let keys = members(fields);
        let variant = has_variants.then(|| {
            let path: syn::Path = syn::parse2(path.clone()).expect("generated variant path");
            let name = &path.segments.last().expect("variant name").ident;
            quote!(Some(stringify!(#name)) =>)
        });
        let count = keys.len() + usize::from(has_variants);
        let value = construct(path.clone(), fields, &keys, keys.iter().map(|key| quote! {
            ::thrum::Data::dev_decode(fields.get(stringify!(#key)).ok_or_else(||
                ::thrum::Error::invalid(stringify!(#key), "missing field in dev value")
            )?)?
        }));
        quote! {
            #variant {
                if fields.len() != #count {
                    return Err(::thrum::Error::invalid(stringify!(#path), "wrong number of fields in dev value"));
                }
                Ok(#value)
            }
        }
    });
    let shapes = variants.iter().map(|(path, fields)| {
        let keys = members(fields);
        let types = types(fields);
        let variant = has_variants.then(|| {
            let path: syn::Path = syn::parse2(path.clone()).expect("generated variant path");
            let name = &path.segments.last().expect("variant name").ident;
            quote!((
                "$variant",
                ::thrum::__derive::DevValue::from(stringify!(#name))
            ),)
        });
        quote!(::thrum::__derive::fields_value([
            #variant
            #((stringify!(#keys), <#types as ::thrum::Data>::dev_shape())),*
        ]))
    });
    let shape = if has_variants {
        quote!(::thrum::__derive::variants_shape(::std::vec![#(#shapes),*]))
    } else {
        quote!(#(#shapes)*)
    };
    let decoded = if has_variants {
        quote! {
            match fields.get("$variant").and_then(|value| value.as_str()) {
                #(#decode,)*
                _ => Err(::thrum::Error::invalid(Self::SCHEMA, "expected a known `$variant` in dev value")),
            }
        }
    } else {
        quote!(#(#decode)*)
    };
    let replace_variant = has_variants.then(|| {
        quote! {
            if fields.contains_key("$variant") {
                *self = Self::dev_decode(value)?;
                return Ok(());
            }
        }
    });
    quote! {
            ::thrum::__derive::dev_fields! {
                fn dev_read(&self) -> ::thrum::__derive::FieldValue {
                    match self { #(#read_fields,)* }
                }

                fn dev_field(&self, field: &[::std::string::String]) -> ::thrum::Result<::thrum::__derive::FieldValue> {
                    let Some((key, rest)) = field.split_first() else { return Ok(self.dev_read()); };
                    match self { #(#pick_fields,)* }
                }

                fn dev_decode(value: &::thrum::__derive::FieldValue) -> ::thrum::Result<Self> {
                    let fields = value.as_object()
                        .ok_or_else(|| ::thrum::Error::invalid(Self::SCHEMA, "expected an object in dev value"))?;
                    #decoded
                }

                fn dev_edit(&mut self, field: &[::std::string::String], value: &::thrum::__derive::FieldValue) -> ::thrum::Result {
                    if field.is_empty() {
                        if let Some(fields) = value.as_object() {
                            #replace_variant
                            for (name, value) in fields {
                                self.dev_edit(::core::slice::from_ref(name), value)?;
                            }
                            return Ok(());
                        }
                    }
                    match self { #(#edit_fields,)* }
                }

                fn dev_shape() -> ::thrum::__derive::FieldValue {
                    #shape
                }
            }
    }
}

fn expand_data(input: &DeriveInput, marker: Option<&str>) -> syn::Result<Tokens> {
    expand_data_with(input, marker, None)
}

fn expand_data_with(
    input: &DeriveInput,
    marker: Option<&str>,
    control: Option<&Tokens>,
) -> syn::Result<Tokens> {
    let name = &input.ident;
    let mut generics = input.generics.clone();
    let (write, read, declaration, variants) = match &input.data {
        Data::Struct(value) => {
            let fields = &value.fields;
            let members = members(fields);
            let types = types(fields);
            let construct = construct(
                quote!(Self),
                fields,
                &members,
                types
                    .iter()
                    .zip(&members)
                    .map(|(ty, member)| quote!(reader.field::<#ty>(stringify!(#member))?)),
            );
            let variants = vec![(quote!(Self), fields)];
            (
                quote!(#(::thrum::Data::write(&self.#members, writer);)*),
                construct,
                quote!(#fields),
                variants,
            )
        }
        Data::Enum(value) => {
            let mut write = Tokens::new();
            let mut read = Tokens::new();
            let mut declaration = Tokens::new();
            let mut variants = Vec::new();
            for (tag, variant) in (0_u32..).zip(&value.variants) {
                let variant_name = &variant.ident;
                let fields = &variant.fields;
                let members = members(fields);
                let types = types(fields);
                let bindings = bindings(fields);
                let path = quote!(Self::#variant_name);
                let pattern = construct(
                    path.clone(),
                    fields,
                    &members,
                    bindings.iter().map(|id| quote!(#id)),
                );
                let decoded = construct(
                    path.clone(),
                    fields,
                    &members,
                    types
                        .iter()
                        .zip(&members)
                        .map(|(ty, member)| quote!(reader.field::<#ty>(stringify!(#member))?)),
                );
                write.extend(quote!(#pattern => {
                    ::thrum::Data::write(&#tag, writer);
                    #(::thrum::Data::write(#bindings, writer);)*
                },));
                read.extend(quote!(#tag => #decoded,));
                declaration.extend(quote!(#variant_name #fields));
                variants.push((path, fields));
            }
            (
                quote!(match self { #write }),
                quote!(match <u32 as ::thrum::Data>::read(reader)? {
                    #read
                    _ => return Err(::thrum::__derive::InvalidData),
                }),
                declaration,
                variants,
            )
        }
        Data::Union(value) => {
            return Err(syn::Error::new(
                value.union_token.span(),
                "T0101: unions have no portable world representation; use a struct or enum",
            ));
        }
    };
    let own_debug = has_own_debug(input);
    let (implementation, same_encoding) = value_traits(name, own_debug, &input.generics, &variants);
    let field_types = variants.iter().flat_map(|(_, fields)| types(fields));
    let variant_sizes = variants.iter().map(|(_, fields)| {
        let types = types(fields);
        quote!(0_usize #(.saturating_add(<#types as ::thrum::Data>::MAX_ENCODED_BYTES))*)
    });
    let tag = usize::from(matches!(input.data, Data::Enum(_))) * 4;
    for parameter in generics.type_params_mut() {
        parameter.bounds.push(syn::parse_quote!(::thrum::Data));
    }
    let (implementation_generics, use_generics, requirements) = generics.split_for_impl();
    let copy = (marker == Some("Component")).then(|| {
        let mut generics = generics.clone();
        for parameter in generics.type_params_mut() {
            parameter
                .bounds
                .push(syn::parse_quote!(::core::marker::Copy));
        }
        let (parameters, args, requirements) = generics.split_for_impl();
        quote!(impl #parameters ::core::marker::Copy for #name #args #requirements {})
    });
    let marker = marker.map(|marker| {
        let mut generics = generics.clone();
        let mut writable = None;
        if marker == "Component" {
            for parameter in generics.type_params_mut() {
                parameter.bounds.push(syn::parse_quote!(::core::marker::Copy));
            }
            let (parameters, args, requirements) = generics.split_for_impl();
            writable = Some(quote! {
                impl #parameters ::thrum::__derive::WritableComponent for #name #args #requirements {}
                impl #parameters ::thrum::__derive::FrameComponent for #name #args #requirements {}
            });
        }
        let (implementation_generics, use_generics, requirements) = generics.split_for_impl();
        let known = match marker {
            "SceneType" => scene_authored(input),
            "PhaseType" => Some(plain_phases(&variants)),
            _ => None,
        };
        let marker = format_ident!("{marker}");
        quote!(impl #implementation_generics ::thrum::#marker for #name #use_generics #requirements { #known } #writable)
    });
    let update = variants.iter().map(|(path, fields)| {
        let values = bindings(fields);
        let pattern = construct(
            path.clone(),
            fields,
            &members(fields),
            values.iter().map(|name| quote!(#name)),
        );
        quote!(#pattern => { #(::thrum::Data::update_players(#values, players, new_tick);)* })
    });
    let dev_fields = expand_dev_fields(&variants, matches!(input.data, Data::Enum(_)));
    let codec = data_codec(input)?;
    let (write, decoded) = if let Some(codec) = codec {
        (
            quote!(#codec::write_fields(self, writer);),
            quote!(#codec::read_fields(reader)),
        )
    } else {
        (write, quote!(Ok(#read)))
    };
    let shape = format!("{name}{}", saved_shape(input)?);
    let saved_types = saved_types(input);
    Ok(quote! {
        #implementation
        #copy
        impl #implementation_generics ::thrum::Data for #name #use_generics #requirements {
            const SCHEMA: &'static str = concat!(module_path!(), "::", stringify!(#name), stringify!(#declaration));
            const SCHEMA_ID: u128 = ::thrum::__derive::schema_id(
                Self::SCHEMA, &[#(<#field_types as ::thrum::Data>::SCHEMA_ID),*],
            );
            const SAVED_ID: u128 = ::thrum::__derive::schema_id(
                #shape, &[#(<#saved_types as ::thrum::Data>::SAVED_ID),*],
            );
            const MAX_ENCODED_BYTES: usize = {
                let mut largest = 0_usize;
                #(let size = #variant_sizes; if size > largest { largest = size; })*
                largest.saturating_add(#tag)
            };
            fn same_encoding(&self, other: &Self) -> bool {
                #same_encoding
            }
            fn write(&self, writer: &mut ::thrum::__derive::DataWriter<'_, '_>) {
                #write
            }
            fn read(reader: &mut ::thrum::__derive::DataReader<'_, '_>) -> ::core::result::Result<Self, ::thrum::__derive::InvalidData> {
                #decoded
            }
            #dev_fields
            fn update_players(&mut self, players: ::thrum::Players<'_>, new_tick: bool) {
                match self { #(#update,)* }
            }
            #control
        }
        #marker
    })
}

/// The phases that a value of the type names with no fields to choose.
fn plain_phases(variants: &[(Tokens, &Fields)]) -> Tokens {
    let plain = variants
        .iter()
        .filter(|(_, fields)| matches!(fields, Fields::Unit))
        .map(|(path, _)| path);
    quote! {
        fn __plain() -> ::std::vec::Vec<Self> {
            ::std::vec![#(#plain),*]
        }
    }
}

/// The type that writes and reads this data in place of its derived fields.
fn data_codec(input: &DeriveInput) -> syn::Result<Option<syn::Path>> {
    let mut codec = None;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("data"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident(OWN_DEBUG) {
                return Ok(());
            }
            if !meta.path.is_ident("codec") || codec.is_some() {
                return Err(meta.error("expected a single data codec"));
            }
            codec = Some(meta.value()?.parse::<syn::Path>()?);
            Ok(())
        })?;
    }
    Ok(codec)
}

/// What a player's saves know of a declaration beside its fields' types: the names of its variants and fields.
fn saved_shape(input: &DeriveInput) -> syn::Result<String> {
    use std::fmt::Write as _;

    let names = |fields: &Fields| -> String {
        let names: Vec<_> = members(fields)
            .into_iter()
            .map(|member| match member {
                Member::Named(name) => name.unraw().to_string(),
                Member::Unnamed(index) => index.index.to_string(),
            })
            .collect();
        format!("{{{}}}", names.join(","))
    };
    let mut shape = match &input.data {
        Data::Struct(value) => names(&value.fields),
        Data::Enum(value) => {
            let mut shape = String::from(" enum ");
            for variant in &value.variants {
                write!(shape, "{}{}", variant.ident.unraw(), names(&variant.fields))
                    .expect("write to a string");
            }
            shape
        }
        Data::Union(_) => String::new(),
    };
    if let Some(codec) = data_codec(input)? {
        write!(shape, " through {}", quote!(#codec)).expect("write to a string");
    }
    Ok(shape)
}

/// The types of every field, in the order `saved_shape` names them.
fn saved_types(input: &DeriveInput) -> Vec<&syn::Type> {
    match &input.data {
        Data::Struct(value) => types(&value.fields),
        Data::Enum(value) => value
            .variants
            .iter()
            .flat_map(|variant| types(&variant.fields))
            .collect(),
        Data::Union(_) => Vec::new(),
    }
}

fn members(fields: &Fields) -> Vec<Member> {
    fields.members().collect()
}

fn types(fields: &Fields) -> Vec<&syn::Type> {
    fields.iter().map(|field| &field.ty).collect()
}

fn bindings(fields: &Fields) -> Vec<Ident> {
    (0..fields.len())
        .map(|index| format_ident!("field_{index}"))
        .collect()
}

fn construct(
    path: Tokens,
    fields: &Fields,
    members: &[Member],
    values: impl Iterator<Item = Tokens>,
) -> Tokens {
    match fields {
        Fields::Named(_) => quote!(#path { #(#members: #values),* }),
        Fields::Unnamed(_) => quote!(#path(#(#values),*)),
        Fields::Unit => path,
    }
}

/// What `data` says of a type that writes its own `Debug`.
const OWN_DEBUG: &str = "own_debug";

fn has_own_debug(input: &DeriveInput) -> bool {
    let data = input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("data"));
    let mut words = data.filter_map(|attr| attr.parse_args::<Ident>().ok());
    words.any(|word| word == OWN_DEBUG)
}

fn value_traits(
    name: &Ident,
    own_debug: bool,
    generics: &syn::Generics,
    variants: &[(Tokens, &Fields)],
) -> (Tokens, Tokens) {
    let mut generics = generics.clone();
    for parameter in generics.type_params_mut() {
        parameter.bounds.push(syn::parse_quote!(::thrum::Data));
    }
    let (parameters, args, requirements) = generics.split_for_impl();
    let mut cloned = Tokens::new();
    let mut equality = Tokens::new();
    let mut encoding_equality = Tokens::new();
    let mut debug = Tokens::new();
    for (path, fields) in variants {
        let members = members(fields);
        let bindings = bindings(fields);
        let right: Vec<_> = (0..fields.len())
            .map(|index| format_ident!("right_{index}"))
            .collect();
        let pattern = construct(
            path.clone(),
            fields,
            &members,
            bindings.iter().map(|id| quote!(#id)),
        );
        let other = construct(
            path.clone(),
            fields,
            &members,
            right.iter().map(|id| quote!(#id)),
        );
        let new_value = construct(
            path.clone(),
            fields,
            &members,
            bindings
                .iter()
                .map(|id| quote!(::core::clone::Clone::clone(#id))),
        );
        cloned.extend(quote!(#pattern => #new_value,));
        equality.extend(quote!((#pattern, #other) => true #(&& #bindings == #right)*,));
        encoding_equality.extend(quote! {
            (#pattern, #other) => true #(&& ::thrum::Data::same_encoding(#bindings, #right))*,
        });
        let label = path.to_string().rsplit("::").next().map_or_else(
            || name.to_string(),
            |variant| {
                if variant == "Self" {
                    name.to_string()
                } else {
                    variant.trim().to_owned()
                }
            },
        );
        let labels = members.iter().map(|member| quote!(#member).to_string());
        let value = match fields {
            Fields::Named(_) => {
                quote!(formatter.debug_struct(#label)#(.field(#labels, #bindings))*.finish())
            }
            Fields::Unnamed(_) => {
                quote!(formatter.debug_tuple(#label)#(.field(#bindings))*.finish())
            }
            Fields::Unit => quote!(formatter.write_str(#label)),
        };
        debug.extend(quote!(#pattern => #value,));
    }
    let different = (variants.len() > 1).then(|| quote!(_ => false,));
    let debug = (!own_debug).then(|| {
        quote! {
            #[automatically_derived]
            impl #parameters ::core::fmt::Debug for #name #args #requirements {
                fn fmt(&self, formatter: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                    match self { #debug }
                }
            }
        }
    });
    let implementation = quote! {
        #[automatically_derived]
        impl #parameters ::core::clone::Clone for #name #args #requirements {
            fn clone(&self) -> Self { match self { #cloned } }
        }
        #[automatically_derived]
        impl #parameters ::core::cmp::PartialEq for #name #args #requirements {
            fn eq(&self, other: &Self) -> bool { match (self, other) { #equality #different } }
        }
        #debug
    };
    (
        implementation,
        quote!(match (self, other) { #encoding_equality #different }),
    )
}

/// Bundle named parameters into one, for a rule or for a frame function.
///
/// The struct's one lifetime is the function's run, and every loan in a field names it, a query's
/// components too: `decks: Query<'t, &'t Deck>`.
///
/// Its fields say who can take it. With something of the screen in it, such as `Me`, `Screen`,
/// `Shown`, `Ui` or a pose, a frame function can. With something that changes the world, or a
/// transform, a rule can. One that only reads what both read serves both. `#[params(frame)]` says
/// that it is for a frame function alone, so that a field which none can take is refused where it
/// is written.
#[proc_macro_derive(Params, attributes(params))]
pub fn params(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand_params(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Where a type names `'static`, which no loan of the world lives for.
fn lasting(ty: Tokens) -> Option<proc_macro2::Span> {
    use proc_macro2::TokenTree;
    let mut quoted = false;
    for token in ty {
        match token {
            TokenTree::Ident(name) if quoted && name == "static" => return Some(name.span()),
            TokenTree::Group(group) => {
                if let Some(span) = lasting(group.stream()) {
                    return Some(span);
                }
            }
            TokenTree::Punct(mark) if mark.as_char() == '\'' => {
                quoted = true;
                continue;
            }
            _ => {}
        }
        quoted = false;
    }
    None
}

/// A field's type as one run lends it: for `'__thrum` in place of the struct's own lifetime.
fn lent(ty: Tokens, lifetime: &syn::Lifetime) -> Tokens {
    use proc_macro2::{Span, TokenTree};
    let mut quoted = false;
    let lent = ty.into_iter().map(|token| {
        let named = std::mem::take(&mut quoted);
        match token {
            TokenTree::Ident(name) if named && name == lifetime.ident => {
                Ident::new("__thrum", Span::call_site()).into()
            }
            TokenTree::Group(group) => {
                let mut inner =
                    proc_macro2::Group::new(group.delimiter(), lent(group.stream(), lifetime));
                inner.set_span(group.span());
                inner.into()
            }
            TokenTree::Punct(mark) => {
                quoted = mark.as_char() == '\'';
                mark.into()
            }
            other => other,
        }
    });
    lent.collect()
}

/// A parameter for a struct that was refused already, so that nothing which takes it is refused as well.
fn refused_params(name: &Ident, frame: bool) -> Tokens {
    let for_a_picture = quote! {
            impl ::thrum::__derive::FrameArgument for #name<'_> {
                type Scratch = ();
                type Item<'__thrum> = #name<'__thrum>;
                fn item<'__thrum>(
                    _: &'__thrum mut (),
                    _: &'__thrum ::thrum::__derive::FrameContext<'_>,
                    _: &::thrum::__derive::EventCursor,
                ) -> ::thrum::Result<Self::Item<'__thrum>> { loop {} }
            }
    };
    if frame {
        return for_a_picture;
    }
    quote! {
        #for_a_picture
        unsafe impl ::thrum::__derive::Param for #name<'_> {
            type State = ();
            type Item<'__thrum> = #name<'__thrum>;
            fn describe(_: &str, _: &mut ::thrum::__derive::ParameterList) {}
            fn read(_: &mut (), _: &::thrum::__derive::ReadContext<'_>) -> ::thrum::Result { Ok(()) }
            fn item<'__thrum>(_: &'__thrum mut (), _: &::thrum::__derive::ReadContext<'_>) -> Self::Item<'__thrum> { loop {} }
        }
    }
}

fn expand_params(input: &DeriveInput) -> syn::Result<Tokens> {
    let name = &input.ident;
    let Data::Struct(data) = &input.data else {
        return Err(syn::Error::new(
            name.span(),
            "T0102: Params needs a struct of rule parameters",
        ));
    };
    let Some(lifetime) = input
        .generics
        .lifetimes()
        .next()
        .map(|param| &param.lifetime)
    else {
        return Err(syn::Error::new(
            name.span(),
            "T0102: Params needs the lifetime of its rule invocation",
        ));
    };
    if input.generics.params.len() != 1 {
        return Err(syn::Error::new(
            name.span(),
            "T0102: Params takes one rule lifetime",
        ));
    }
    let members = members(&data.fields);
    let indices: Vec<_> = (0..members.len()).map(syn::Index::from).collect();
    let field_types = types(&data.fields);
    let mut frame = false;
    for attr in input
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("params"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("frame") {
                frame = true;
                Ok(())
            } else {
                Err(meta.error("expected `frame` in #[params(frame)]"))
            }
        })?;
    }
    if let Some(span) = field_types.iter().find_map(|ty| lasting(quote!(#ty))) {
        let message = format!(
            "T0102: Params lends its fields for one run of the rule, so write `{lifetime}` here in place of `'static`"
        );
        let refusal = syn::Error::new(span, message).into_compile_error();
        let stub = refused_params(name, frame);
        return Ok(quote!(#refusal #stub));
    }
    // The types of the fields decide who can take the struct, and never what they are called: an
    // alias hides a write, and a game may have a `Session` of its own. So it serves a rule where
    // every field does and a frame function where every field does. The lifetime of each bound lets
    // it name a type that never meets it. A bound that isn't met leaves functions that nothing can
    // call, and a shared library has every function that isn't inline: the compiler fails on them.
    let lent: Vec<_> = field_types
        .iter()
        .map(|ty| lent(quote!(#ty), lifetime))
        .collect();
    let takes = |parameter: Tokens| quote!(where #(#field_types: for<'__thrum> ::thrum::__derive::#parameter<Item<'__thrum> = #lent>,)*);
    let for_a_picture = {
        let bounds = if frame {
            Tokens::new()
        } else {
            takes(quote!(FrameArgument))
        };
        let construct = construct(quote!(#name), &data.fields, &members, field_types.iter().zip(&indices).map(|(ty, index)| {
            quote!(<#ty as ::thrum::__derive::FrameArgument>::item(&mut scratch.#index, context, cursor)?)
        }));
        quote! {
            #[automatically_derived]
            impl<#lifetime> ::thrum::__derive::FrameArgument for #name<#lifetime> #bounds {
                type Scratch = (#(<#field_types as ::thrum::__derive::FrameArgument>::Scratch,)*);
                type Item<'__thrum> = #name<'__thrum>;
                const READS_EVENTS: bool = false #(|| <#field_types as ::thrum::__derive::FrameArgument>::READS_EVENTS)*;
                const USES_UI: bool = false #(|| <#field_types as ::thrum::__derive::FrameArgument>::USES_UI)*;

                #[inline]
                fn screens(values: &mut Vec<::thrum::__derive::MakeValue>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::screens(values);)*
                }
                #[inline]
                fn captures(bindings: &mut Vec<(Option<::thrum::InputContext>, bool)>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::captures(bindings);)*
                }
                #[inline]
                fn touch_bindings(bindings: &mut Vec<(Option<::thrum::InputContext>, &'static [::thrum::__derive::TouchBinding])>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::touch_bindings(bindings);)*
                }
                #[inline]
                fn actions(maps: &mut Vec<::thrum::__derive::ActionMap>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::actions(maps);)*
                }
                #[inline]
                fn columns(columns: &mut Vec<::thrum::__derive::Column>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::columns(columns);)*
                }
                #[inline]
                fn needs(needs: &mut Vec<::thrum::__derive::Need>) {
                    #(<#field_types as ::thrum::__derive::FrameArgument>::needs(needs);)*
                }
                #[inline]
                fn item<'__thrum>(
                    scratch: &'__thrum mut Self::Scratch,
                    context: &'__thrum ::thrum::__derive::FrameContext<'_>,
                    cursor: &::thrum::__derive::EventCursor,
                ) -> ::thrum::Result<Self::Item<'__thrum>> {
                    Ok(#construct)
                }
            }
        }
    };
    if frame {
        return Ok(for_a_picture);
    }
    let labels = members.iter().map(|member| quote!(#member).to_string());
    let bounds = takes(quote!(Param));
    let construct = construct(quote!(#name), &data.fields, &members, field_types.iter().zip(&indices).map(|(ty, index)| {
        quote!(<#ty as ::thrum::__derive::Param>::item(&mut state.#index, context))
    }));
    Ok(quote! {
        #for_a_picture
        #[automatically_derived]
        unsafe impl<#lifetime> ::thrum::__derive::Param for #name<#lifetime> #bounds {
            type State = (#(<#field_types as ::thrum::__derive::Param>::State,)*);
            type Item<'__thrum> = #name<'__thrum>;
            #[inline]
            fn describe(name: &str, list: &mut ::thrum::__derive::ParameterList) {
                #(<#field_types as ::thrum::__derive::Param>::describe(&format!("{name}.{}", #labels), list);)*
            }
            #[inline]
            fn read(state: &mut Self::State, context: &::thrum::__derive::ReadContext<'_>) -> ::thrum::Result {
                #(<#field_types as ::thrum::__derive::Param>::read(&mut state.#indices, context)?;)*
                Ok(())
            }
            #[inline]
            fn item<'__thrum>(state: &'__thrum mut Self::State, context: &::thrum::__derive::ReadContext<'_>) -> Self::Item<'__thrum> {
                #construct
            }
            #[inline]
            fn journal(state: &mut Self::State, context: &mut ::thrum::__derive::Context<'_, '_>) -> ::thrum::Result {
                let result = Ok(());
                #(let result = result.and(<#field_types as ::thrum::__derive::Param>::journal(&mut state.#indices, context));)*
                result
            }
            #[inline]
            fn write(state: &mut Self::State, context: &mut ::thrum::__derive::Context<'_, '_>) -> ::thrum::Result {
                #(<#field_types as ::thrum::__derive::Param>::write(&mut state.#indices, context)?;)*
                Ok(())
            }
        }
        #[automatically_derived]
        impl<#lifetime> ::thrum::__derive::ReadOnly for #name<#lifetime>
        #bounds #(#field_types: for<'__thrum> ::thrum::__derive::ReadOnly,)*
        {}
    })
}

mod choice;
mod content;
mod settings;

/// Decode authored records and check their supported field types.
#[proc_macro_derive(Content, attributes(content))]
pub fn content(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    content::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// Register shared defaults as a game resource.
#[proc_macro_derive(Settings, attributes(slider, toggle, choice, readout, label))]
pub fn settings(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    settings::expand(&input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

/// The source build of the SDK's rule and wire derives.
#[doc(hidden)]
#[proc_macro]
pub fn simulation_build(_: TokenStream) -> TokenStream {
    let build = env!("THRUM_SIMULATION_BUILD");
    quote::quote!(#build).into()
}

#[cfg(test)]
mod tests {
    use syn::{ImplItem, Item, parse_quote};

    /// A struct that only a rule can take has the functions of a frame parameter all the same, whose
    /// bounds are never met. The compiler stops with a fault of its own on such a function in the
    /// shared library of an engine or a game, unless it is inline.
    #[test]
    fn no_function_of_a_parameter_struct_goes_into_a_shared_library() {
        let input = parse_quote!(
            struct Doorposts<'t> {
                level: Level3d<'t>,
                used: Emit<'t, Used>,
            }
        );
        let written = super::expand_params(&input).expect("a struct of parameters");
        let file: syn::File = syn::parse2(written).expect("Rust");
        let mut functions = 0;
        for item in &file.items {
            let Item::Impl(item) = item else { continue };
            for own in &item.items {
                let ImplItem::Fn(own) = own else { continue };
                functions += 1;
                let inline = own.attrs.iter().any(|attr| attr.path().is_ident("inline"));
                assert!(inline, "{}", own.sig.ident);
            }
        }
        assert_eq!(functions, 12);
    }
}
