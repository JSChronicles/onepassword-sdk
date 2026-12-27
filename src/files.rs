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
        Ok(self
            .stream_file(vault, item, file)
            .await?
            .0
            .bytes()
            .await?
            .to_vec())
    }
    /// Start an attachment download without buffering the body.
    pub async fn stream_file(
        &self,
        vault: &str,
        item: &str,
        file: &str,
    ) -> Result<Download, Error> {
        let request = self.request(
            Method::GET,
            &["vaults", vault, "items", item, "files", file, "content"],
        )?;
        Ok(Download(send(request).await?))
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

    /// Open an attachment for incremental reading.
    pub async fn stream(&self, id: &str) -> Result<Download, Error> {
        self.client.stream_file(self.vault, self.item, id).await
    }

    /// Download one attachment into memory.
    pub async fn download(&self, id: &str) -> Result<Vec<u8>, Error> {
        self.client.download_file(self.vault, self.item, id).await
    }
}

/// Incremental response body. Dropping this handle stops reading.
pub struct Download(reqwest::Response);

impl Download {
    /// Read the next chunk of confidential bytes, or None at end of file.
    pub async fn chunk(&mut self) -> Result<Option<bytes::Bytes>, Error> {
        Ok(self.0.chunk().await?)
    }

    /// Copy remaining bytes with backpressure. The caller owns flushing and
    /// cleanup of any partial output on cancellation or failure.
    pub async fn copy_to<W: tokio::io::AsyncWrite + Unpin + ?Sized>(
        mut self,
        writer: &mut W,
    ) -> Result<u64, Error> {
        use tokio::io::AsyncWriteExt;
        let mut copied = 0;
        while let Some(chunk) = self.chunk().await? {
            writer
                .write_all(&chunk)
                .await
                .map_err(|e| Error::Write(e.kind()))?;
            copied += chunk.len() as u64;
        }
        Ok(copied)
    }
}
impl Drop for File {
    fn drop(&mut self) {
        zeroize::Zeroize::zeroize(&mut self.content);
    }
}
