use super::{Client, Error, json, send};
use reqwest::Method;
use serde::Deserialize;

/// File metadata and optional inline content.
#[derive(Deserialize)]
pub struct File {
    /// File ID.
    pub id: String,
    /// Original file name.
    pub name: String,
    /// Size in bytes.
    pub size: u64,
    /// Base64 content when requested and available.
    pub content: Option<String>,
}

impl Client {
    /// List attachments. Set inline to request Base64 content.
    pub async fn list_files(
        &self,
        vault: &str,
        item: &str,
        inline: bool,
    ) -> Result<Vec<File>, Error> {
        json(
            self.request(Method::GET, &["vaults", vault, "items", item, "files"])?
                .query(&[("inline_files", inline)]),
        )
        .await
    }

    /// Fetch one attachment's metadata and optional inline content.
    pub async fn get_file(
        &self,
        vault: &str,
        item: &str,
        file: &str,
        inline: bool,
    ) -> Result<File, Error> {
        json(
            self.request(
                Method::GET,
                &["vaults", vault, "items", item, "files", file],
            )?
            .query(&[("inline_files", inline)]),
        )
        .await
    }

    /// Download the complete file into memory as raw bytes.
    pub async fn download_file(
        &self,
        vault: &str,
        item: &str,
        file: &str,
    ) -> Result<Vec<u8>, Error> {
        let request = self.request(
            Method::GET,
            &["vaults", vault, "items", item, "files", file, "content"],
        )?;
        Ok(send(request).await?.bytes().await?.to_vec())
    }
}

/// Attachment operations scoped to a vault and item ID.
#[derive(Clone, Copy)]
pub struct Files<'a> {
    client: &'a Client,
    vault: &'a str,
    item: &'a str,
}

impl Client {
    /// Scope file operations to an item without sending a request.
    pub fn files<'a>(&'a self, vault: &'a str, item: &'a str) -> Files<'a> {
        Files {
            client: self,
            vault,
            item,
        }
    }
}

impl Files<'_> {
    /// List metadata without inline contents.
    pub async fn list(&self) -> Result<Vec<File>, Error> {
        self.client.list_files(self.vault, self.item, false).await
    }

    /// Read metadata without downloading the attachment.
    pub async fn get(&self, id: &str) -> Result<File, Error> {
        self.client.get_file(self.vault, self.item, id, false).await
    }

    /// Download one attachment into memory.
    pub async fn download(&self, id: &str) -> Result<Vec<u8>, Error> {
        self.client.download_file(self.vault, self.item, id).await
    }
}
