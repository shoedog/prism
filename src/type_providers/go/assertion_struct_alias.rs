//! A literal struct alias has its own field shape for selector resolution.

use super::{concrete_receiver, owner_partition, GoTypeData, GoTypeProvider};
use crate::ast::ParsedFile;
use crate::resolution::GoOwnerIdentity;
use std::collections::BTreeSet;
use tree_sitter::Node;

impl GoTypeProvider {
    pub(super) fn alias_form(
        data: &mut GoTypeData,
        owner: &GoOwnerIdentity,
        file: &str,
        parsed: &ParsedFile,
        ty: Node<'_>,
        target: &str,
    ) -> concrete_receiver::GoTypeDeclarationForm {
        use concrete_receiver::GoTypeDeclarationForm;
        match ty.kind() {
            "interface_type" => GoTypeDeclarationForm::Interface,
            "struct_type" => {
                let (fields, embedded, unresolved_embedded_fields) =
                    Self::extract_struct_fields(&ty, parsed);
                data.struct_declarations
                    .entry(owner.clone())
                    .or_default()
                    .insert(owner_partition::GoStructDeclaration {
                        defining_file: file.to_owned(),
                        fields: fields.into_iter().collect(),
                        embedded_fields: embedded
                            .into_iter()
                            .map(|field| (field.name, field.raw_type))
                            .collect(),
                        unresolved_embedded_fields,
                        embedded_types: BTreeSet::new(),
                    });
                GoTypeDeclarationForm::Struct
            }
            _ => GoTypeDeclarationForm::Alias {
                target: target.to_owned(),
            },
        }
    }
}
