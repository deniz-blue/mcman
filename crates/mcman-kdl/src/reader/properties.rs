use std::{collections::BTreeMap, fmt::Display, str::FromStr};

use kdl::KdlEntry;

use crate::{reader::describing::Ask, EntryDescription, Position, Reader, ValueKind};

impl<'a> Reader<'a, '_> {
    pub fn property(&mut self, described: &'static EntryDescription) -> Option<String> {
        let entry = self.take_property(described, false)?;
        self.string(entry)
    }

    pub fn id_property(&mut self, described: &'static EntryDescription) -> Option<String> {
        let entry = self.take_property(described, false)?;
        self.id(entry)
    }

    pub fn list_property(&mut self, described: &'static EntryDescription) -> Vec<String> {
        self.property(described)
            .map(|value| value.split_whitespace().map(str::to_owned).collect())
            .unwrap_or_default()
    }

    pub fn required_property(&mut self, described: &'static EntryDescription) -> String {
        let Some(entry) = self.required_entry(described) else {
            return String::new();
        };

        self.string(entry).unwrap_or_default()
    }

    pub fn parsed_property<T: FromStr>(&mut self, described: &'static EntryDescription) -> Option<T>
    where
        T::Err: Display,
    {
        let entry = self.take_property(described, false)?;
        self.parse(entry)
    }

    pub fn any_properties(
        &mut self,
        well_known: &[&'static EntryDescription],
    ) -> BTreeMap<String, String> {
        for described in well_known {
            self.note(described, Ask::Property, false);
        }
        self.note_any_property();
        let node = self.node;
        let mut properties = BTreeMap::new();

        for entry in node.entries() {
            let Some(name) = entry.name() else { continue };
            self.properties_read.push(name.value());

            if let Some(value) = self.string(entry) {
                properties.insert(name.value().to_owned(), value);
            }
        }

        properties
    }

    pub fn unsigned_property(&mut self, described: &'static EntryDescription) -> Option<u64> {
        let name = described.name;
        let entry = self.take_property(described, false)?;

        let Some(value) = entry.value().as_integer() else {
            self.errors
                .push(entry.span(), format!("`{name}` must be a number"));
            return None;
        };

        if value < 0 {
            self.errors
                .push(entry.span(), format!("`{name}` cannot be negative"));
            return None;
        }

        if let Ok(value) = u64::try_from(value) {
            Some(value)
        } else {
            self.errors
                .push(entry.span(), format!("`{name}` is too large"));
            None
        }
    }

    pub fn flag_property(&mut self, described: &'static EntryDescription) -> bool {
        self.bool_property(described).unwrap_or(false)
    }

    pub fn bool_property(&mut self, described: &'static EntryDescription) -> Option<bool> {
        let name = described.name;
        let entry = self.take_property(described, false)?;
        let value = entry.value().as_bool();

        if value.is_none() {
            self.errors
                .push(entry.span(), format!("`{name}` must be #true or #false"));
        }

        value
    }

    fn required_entry(&mut self, described: &'static EntryDescription) -> Option<&'a KdlEntry> {
        let entry = self.take_property(described, true);

        if entry.is_none() && self.unmet.is_none() {
            self.reject(format!("property `{}` is required", described.name));
        }

        entry
    }

    fn take_property(
        &mut self,
        described: &'static EntryDescription,
        required: bool,
    ) -> Option<&'a KdlEntry> {
        self.note(described, Ask::Property, required);
        self.properties_read.push(described.name);
        let entry = self.node.entry(described.name);
        if let Some((written, other)) = entry.zip(described.instead_of) {
            if self.node.entry(other).is_some() {
                let message = format!("write `{other}=` or `{}=`, not both", described.name);
                self.errors.push(written.span(), message);
            }
        }

        let Some((deciding, value)) = self.unmet else {
            return entry;
        };

        if let Some(entry) = entry {
            let property = described.name;
            let message = if self.is_asked_positionally(deciding) {
                format!("`{property}` is only for `{value}`")
            } else {
                let value = match (deciding.values, value) {
                    (ValueKind::Boolean, "yes") => "#true",
                    _ => value,
                };
                format!("`{property}` needs `{}={value}`", deciding.name)
            };
            self.errors.push(entry.span(), message);
        }

        None
    }

    fn is_asked_positionally(&self, wanted: &EntryDescription) -> bool {
        self.asked().entries.iter().any(|asked| {
            asked.entry.name == wanted.name && matches!(asked.position, Position::Argument(_))
        })
    }
}
