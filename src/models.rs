use crate::{Error, Item, Items};
use serde::{Deserialize, Serialize};
use std::fmt;

/// Known Connect categories and forward-compatible wire values.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Category {
    /// A login.
    Login,
    /// An individual password.
    Password,
    /// A secure note.
    SecureNote,
    /// An API credential.
    ApiCredential,
    /// Another category, preserved verbatim.
    #[serde(untagged)]
    Other(String),
}

/// Connect field types.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum FieldKind {
    /// Plain text.
    String,
    /// A concealed value.
    Concealed,
    /// A date.
    Date,
    /// A one-time password.
    Otp,
    /// Another field type, preserved verbatim.
    #[serde(untagged)]
    Other(String),
}

/// Send the exact title filter to Connect and filter category locally.
#[derive(Default)]
pub struct ItemFilter<'a> {
    /// Optional exact title.
    pub title: Option<&'a str>,
    /// Optional category.
    pub category: Option<Category>,
}

/// Character groups supported by the Connect password generator.
#[derive(Clone, Copy, Serialize, Debug)]
#[serde(rename_all = "UPPERCASE")]
pub enum CharacterSet {
    /// Alphabetic characters.
    Letters,
    /// Numeric characters.
    Digits,
    /// Special characters.
    Symbols,
}

/// Server-side password generation. Omitted settings use Connect defaults.
#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PasswordRecipe {
    /// Desired password length.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub length: Option<std::num::NonZeroU16>,
    /// Allowed groups. Leave empty for the server default.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub character_sets: Vec<CharacterSet>,
    /// Characters to omit.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub exclude_characters: String,
}

#[derive(Serialize)]
#[serde(untagged)]
enum Input<'a> {
    Literal {
        value: &'a str,
    },
    Generated {
        generate: bool,
        recipe: PasswordRecipe,
    },
}

/// Draft scoped to a vault when submitted through Items::create.
#[derive(Serialize)]
pub struct NewItem<'a> {
    title: &'a str,
    category: Category,
    fields: Vec<NewField<'a>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<&'a str>,
}

#[derive(Serialize)]
struct NewField<'a> {
    label: &'a str,
    #[serde(rename = "type")]
    kind: FieldKind,
    #[serde(flatten)]
    input: Input<'a>,
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    purpose: Option<&'static str>,
}

redacted_debug!(
    PasswordRecipe,
    Category,
    FieldKind,
    ItemFilter<'_>,
    NewItem<'_>
);

impl<'a> NewItem<'a> {
    /// Start a new item.
    pub fn new(title: &'a str, category: Category) -> Self {
        Self {
            title,
            category,
            fields: vec![],
            tags: vec![],
        }
    }
    /// Prepopulate a login with standard username and password fields.
    pub fn login(title: &'a str, username: &'a str, password: &'a str) -> Self {
        Self::login_with(title, username, Input::Literal { value: password })
    }

    /// Ask Connect to generate and save the password while creating a login.
    pub fn generated_login(title: &'a str, username: &'a str, recipe: PasswordRecipe) -> Self {
        Self::login_with(
            title,
            username,
            Input::Generated {
                generate: true,
                recipe,
            },
        )
    }

    fn login_with(title: &'a str, username: &'a str, input: Input<'a>) -> Self {
        let mut draft = Self::new(title, Category::Login);
        draft.fields = vec![
            NewField {
                label: "username",
                kind: FieldKind::String,
                input: Input::Literal { value: username },
                id: Some("username"),
                purpose: Some("USERNAME"),
            },
            NewField {
                label: "password",
                kind: FieldKind::Concealed,
                input,
                id: Some("password"),
                purpose: Some("PASSWORD"),
            },
        ];
        draft
    }
    /// Append a labeled custom field.
    pub fn field(mut self, label: &'a str, kind: FieldKind, value: &'a str) -> Self {
        self.fields.push(NewField {
            label,
            kind,
            input: Input::Literal { value },
            id: None,
            purpose: None,
        });
        self
    }
    /// Append a tag.
    pub fn tag(mut self, tag: &'a str) -> Self {
        self.tags.push(tag);
        self
    }
}

impl Items<'_> {
    /// Create an item with this handle's vault ID.
    pub async fn create(&self, draft: &NewItem<'_>) -> Result<Item, Error> {
        let mut body = serde_json::to_value(draft).map_err(|_| Error::Decode)?;
        body["vault"] = serde_json::json!({"id":self.vault});
        self.client.create_item(self.vault, &body).await
    }
    /// List matching item summaries.
    pub async fn list_filtered(&self, filter: ItemFilter<'_>) -> Result<Vec<Item>, Error> {
        let mut items = self.client.list_items(self.vault, filter.title).await?;
        items.retain(|item| {
            filter.title.is_none_or(|t| item.title == t)
                && filter.category.as_ref().is_none_or(|c| &item.category == c)
        });
        Ok(items)
    }
}
