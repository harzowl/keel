//! Validate and mirror mutually exclusive settings.

use quote::ToTokens;

use super::{Field, FieldKind, Schema, is_bool_type};

impl Schema {
    /// Validates conflict targets and mirrors every relation onto its peer.
    pub(super) fn normalize_conflicts(&mut self) -> syn::Result<()> {
        let names = self
            .fields
            .iter()
            .map(|field| field.attrs.ident.to_string())
            .collect::<Vec<_>>();
        let bools = self.fields.iter().map(is_bool_leaf).collect::<Vec<_>>();
        let mut relations = self
            .fields
            .iter()
            .map(|field| field.attrs.conflicts.clone())
            .collect::<Vec<_>>();

        for index in 0..self.fields.len() {
            validate_field(self, index, &names, &bools, &mut relations)?;
        }

        for (index, list) in relations.iter_mut().enumerate() {
            list.sort_by_key(|target| names.iter().position(|name| name == target));
            list.dedup();
            self.fields[index].attrs.conflicts = list.clone();
        }

        Ok(())
    }
}

/// Validates one field's conflict list and adds reverse relations.
fn validate_field(
    schema: &Schema,
    index: usize,
    names: &[String],
    bools: &[bool],
    relations: &mut [Vec<String>],
) -> syn::Result<()> {
    if relations[index].is_empty() {
        return Ok(());
    }

    if !bools[index] {
        return Err(syn::Error::new_spanned(
            &schema.fields[index].attrs.ident,
            "conflict needs a boolean toggle field",
        ));
    }

    for target in relations[index].clone() {
        validate_target(schema, index, &target, names, bools, relations)?;
    }

    Ok(())
}

/// Validates one conflict target and mirrors the edge back to the peer.
fn validate_target(
    schema: &Schema,
    index: usize,
    target: &str,
    names: &[String],
    bools: &[bool],
    relations: &mut [Vec<String>],
) -> syn::Result<()> {
    if target == names[index] {
        return Err(syn::Error::new_spanned(
            &schema.fields[index].attrs.ident,
            "a setting cannot conflict with itself",
        ));
    }

    let Some(other) = names.iter().position(|name| name == target) else {
        return Err(syn::Error::new_spanned(
            &schema.fields[index].attrs.ident,
            format!("unknown conflict field '{target}'"),
        ));
    };

    if !bools[other] {
        return Err(syn::Error::new_spanned(
            &schema.fields[other].attrs.ident,
            "conflict target must be a boolean toggle field",
        ));
    }

    let name = names[index].clone();

    if !relations[other].contains(&name) {
        relations[other].push(name);
    }

    Ok(())
}

/// Returns whether a field is a non-optional boolean leaf.
fn is_bool_leaf(field: &Field) -> bool {
    let FieldKind::Leaf {
        inner,
        optional: false,
        ..
    } = &field.kind
    else {
        return false;
    };

    is_bool_type(&inner.to_token_stream().to_string())
}
