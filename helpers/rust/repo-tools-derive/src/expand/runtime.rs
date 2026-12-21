//! Generate in-app field accessors and default values from the schema.

use proc_macro2::TokenStream;
use quote::{ToTokens, quote};
use syn::{Ident, LitStr};

use crate::model::{DefaultValue, Field, FieldKind, Schema, is_bool_type, is_numeric_type};

/// Which runtime value shape one leaf field supports.
enum LeafAccess {
    /// A boolean toggle field.
    Bool,

    /// A value-enum field rendered as text.
    Text,

    /// A numeric field rendered as a slider value.
    Number,
}

/// Getter and setter arm tokens for one supported leaf field.
struct LeafArms {
    /// Getter match arm tokens.
    get: TokenStream,

    /// Setter match arm tokens.
    set: TokenStream,
}

impl Schema {
    /// Builds generated `Default` from the declared config defaults.
    pub(super) fn default_impl(&self) -> TokenStream {
        let name = &self.name;
        let fields = self.fields.iter().map(|field| {
            let ident = &field.attrs.ident;
            let default_expr = default_value(field);

            quote!(#ident: #default_expr)
        });
        let body = quote!(Self { #(#fields),* });

        quote! {
            impl ::std::default::Default for #name {
                fn default() -> Self {
                    #body
                }
            }
        }
    }

    /// Builds generated in-app value getters and setters for one settings type.
    pub(super) fn accessors(&self) -> TokenStream {
        if self.prefix.is_some() {
            root_accessors(self)
        } else {
            section_accessors(self)
        }
    }
}

/// Returns the expression for one field's generated default.
fn default_value(field: &Field) -> TokenStream {
    match &field.kind {
        FieldKind::Section { section } => quote!(#section::default()),
        FieldKind::Leaf { optional, .. } if *optional => quote!(None),
        FieldKind::Leaf { default, .. } => match default.as_ref() {
            DefaultValue::Expr { default_expr } => quote!(#default_expr),
            DefaultValue::Default | DefaultValue::None => {
                quote!(::std::default::Default::default())
            }
        },
    }
}

/// Builds root accessors that dispatch a section and field key to its section.
fn root_accessors(schema: &Schema) -> TokenStream {
    let name = &schema.name;
    let get_arms = schema
        .fields
        .iter()
        .filter_map(|field| section_arm(field, |ident| quote!(self.#ident.in_ui_value(field))));
    let set_arms = schema.fields.iter().filter_map(|field| {
        section_arm(
            field,
            |ident| quote!(self.#ident.set_in_ui_value(field, setting_value)),
        )
    });
    let get = get_method(
        "Reads a linked setting value by section key and field key.",
        quote!(section: &str,),
        quote!(section),
        &get_arms.collect::<Vec<_>>(),
    );
    let set = set_method(
        "Writes a linked setting value by section key and field key.",
        quote!(section: &str,),
        quote!(section),
        &set_arms.collect::<Vec<_>>(),
    );
    let reset_arms = schema.fields.iter().filter_map(|field| {
        section_arm(field, |ident| quote!(self.#ident.reset_in_ui_value(field)))
    });
    let reset = reset_method(
        "Resets a linked setting to its schema default by section key and field key.",
        quote!(section: &str,),
        quote!(section),
        &reset_arms.collect::<Vec<_>>(),
    );
    quote! {
        impl #name {
            #get
            #set
            #reset
        }
    }
}

/// Builds a root dispatch arm for one section field.
fn section_arm(field: &Field, call: impl FnOnce(&Ident) -> TokenStream) -> Option<TokenStream> {
    let FieldKind::Section { .. } = &field.kind else {
        return None;
    };
    let ident = &field.attrs.ident;
    let key = field_key(field);
    let call = call(ident);

    Some(quote!(#key => #call,))
}

/// Builds the getter method for root or section accessors.
fn get_method(
    doc: &str,
    section_param: TokenStream,
    subject: TokenStream,
    arms: &[TokenStream],
) -> TokenStream {
    quote! {
        #[doc = #doc]
        pub fn in_ui_value(
            &self,
            #section_param
            field: &str,
        ) -> Option<::repo_tools::config::UiValue> {
            match #subject {
                #(#arms)*
                _ => None,
            }
        }
    }
}

/// Builds the setter method for root or section accessors.
fn set_method(
    doc: &str,
    section_param: TokenStream,
    subject: TokenStream,
    arms: &[TokenStream],
) -> TokenStream {
    quote! {
        #[doc = #doc]
        pub fn set_in_ui_value(
            &mut self,
            #section_param
            field: &str,
            setting_value: ::repo_tools::config::UiValue,
        ) -> bool {
            match #subject {
                #(#arms)*
                _ => false,
            }
        }
    }
}

/// Builds the reset method for root or section accessors.
fn reset_method(
    doc: &str,
    section_param: TokenStream,
    subject: TokenStream,
    arms: &[TokenStream],
) -> TokenStream {
    quote! {
        #[doc = #doc]
        pub fn reset_in_ui_value(
            &mut self,
            #section_param
            field: &str,
        ) -> bool {
            match #subject {
                #(#arms)*
                _ => false,
            }
        }
    }
}

/// Builds a section's field accessors for boolean and value-enum leaves.
fn section_accessors(schema: &Schema) -> TokenStream {
    let name = &schema.name;
    let mut get_arms = Vec::new();
    let mut set_arms = Vec::new();

    for field in &schema.fields {
        if let Some(arms) = leaf_arms(field, schema) {
            get_arms.push(arms.get);
            set_arms.push(arms.set);
        }
    }

    let reset_arms = schema
        .fields
        .iter()
        .filter_map(|field| leaf_reset_arm(field, schema))
        .collect::<Vec<_>>();
    let get = get_method(
        "Reads one linked setting value in this section by field key.",
        TokenStream::new(),
        quote!(field),
        &get_arms,
    );
    let set = set_method(
        "Writes one linked setting value in this section by field key.",
        TokenStream::new(),
        quote!((field, setting_value)),
        &set_arms,
    );
    let reset = reset_method(
        "Resets one linked setting to its schema default by field key.",
        TokenStream::new(),
        quote!(field),
        &reset_arms,
    );
    quote! {
        impl #name {
            #get
            #set
            #reset
        }
    }
}

/// Builds paired getter and setter arms for one supported leaf field.
fn leaf_arms(field: &Field, schema: &Schema) -> Option<LeafArms> {
    let FieldKind::Leaf {
        inner, value_enum, ..
    } = &field.kind
    else {
        return None;
    };
    let ident = &field.attrs.ident;
    let key = field_key(field);
    let ty = inner.to_token_stream().to_string();
    let access = if is_bool_type(&ty) {
        LeafAccess::Bool
    } else if *value_enum {
        LeafAccess::Text
    } else if is_numeric_type(&ty) {
        LeafAccess::Number
    } else {
        return None;
    };

    let arms = match access {
        LeafAccess::Bool => bool_arms(&key, ident, &conflict_idents(field, schema)),
        LeafAccess::Text => text_arms(&key, ident, inner),
        LeafAccess::Number => number_arms(&key, ident, inner),
    };

    Some(arms)
}

/// Returns the sibling field identifiers named by one field's conflicts.
fn conflict_idents(field: &Field, schema: &Schema) -> Vec<Ident> {
    field
        .attrs
        .conflicts
        .iter()
        .filter_map(|target| {
            schema
                .fields
                .iter()
                .find(|candidate| candidate.attrs.ident == target.as_str())
                .map(|candidate| candidate.attrs.ident.clone())
        })
        .collect()
}

/// Builds the reset arm for one supported leaf field.
fn leaf_reset_arm(field: &Field, schema: &Schema) -> Option<TokenStream> {
    leaf_arms(field, schema)?;

    let ident = &field.attrs.ident;
    let key = field_key(field);
    let default_expr = default_value(field);
    let conflicts = conflict_idents(field, schema);
    let enforce = if conflicts.is_empty() {
        TokenStream::new()
    } else {
        let disable = conflicts.iter().map(|other| quote!(self.#other = false;));
        quote! {
            if self.#ident {
                #(#disable)*
            }
        }
    };

    Some(quote! {
        #key => {
            self.#ident = #default_expr;
            #enforce
            true
        },
    })
}

/// Builds getter and setter arms for a boolean leaf.
fn bool_arms(key: &LitStr, ident: &Ident, conflicts: &[Ident]) -> LeafArms {
    let variant = Ident::new("Bool", ident.span());
    let get = value_get(key, &variant, quote!(self.#ident));
    let disable = conflicts.iter().map(|other| quote!(self.#other = false;));
    let set = value_set(
        key,
        &variant,
        quote! {
            self.#ident = setting_value;
            if setting_value {
                #(#disable)*
            }
        },
    );

    LeafArms { get, set }
}

/// Builds getter and setter arms for a value-enum leaf.
fn text_arms(key: &LitStr, ident: &Ident, ty: &syn::Type) -> LeafArms {
    let variant = Ident::new("Text", ident.span());
    let get = value_get(key, &variant, quote!(self.#ident.to_string()));
    let set = value_set(key, &variant, text_set_body(ident, ty));

    LeafArms { get, set }
}

/// Builds getter and setter arms for a numeric slider field.
fn number_arms(key: &LitStr, ident: &Ident, ty: &syn::Type) -> LeafArms {
    let variant = Ident::new("Number", ident.span());
    let get = value_get(key, &variant, quote!(self.#ident as f32));
    let set = value_set(key, &variant, quote!(self.#ident = setting_value as #ty;));

    LeafArms { get, set }
}

/// Builds one getter arm over an `UiValue` variant.
fn value_get(key: &LitStr, variant: &Ident, field_value: TokenStream) -> TokenStream {
    quote! {
        #key => Some(::repo_tools::config::UiValue::#variant { setting_value: #field_value }),
    }
}

/// Builds one setter arm over an `UiValue` variant.
fn value_set(key: &LitStr, variant: &Ident, assign: TokenStream) -> TokenStream {
    quote! {
        (#key, ::repo_tools::config::UiValue::#variant { setting_value }) => {
            #assign
            true
        },
    }
}

/// Builds the parse-and-assign body for a value-enum setter arm.
fn text_set_body(ident: &Ident, ty: &syn::Type) -> TokenStream {
    quote! {
        match setting_value.parse::<#ty>() {
            Ok(parsed_setting) => self.#ident = parsed_setting,
            Err(_) => return false,
        }
    }
}

/// Builds the string key literal for one field.
fn field_key(field: &Field) -> LitStr {
    let ident = &field.attrs.ident;

    LitStr::new(&ident.to_string(), ident.span())
}
