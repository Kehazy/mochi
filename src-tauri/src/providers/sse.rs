//! Lecture des flux : Server-Sent Events et lignes JSON.

use super::{network, ProviderError};
use futures_util::StreamExt;

/// Découpe un flux d'octets en lignes complètes, sans couper les caractères UTF-8.
#[derive(Default)]
pub struct LineBuffer {
    buf: Vec<u8>,
}

impl LineBuffer {
    pub fn push(&mut self, bytes: &[u8]) -> Vec<String> {
        self.buf.extend_from_slice(bytes);
        let mut lines = vec![];
        while let Some(i) = self.buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buf.drain(..=i).collect();
            lines.push(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string());
        }
        lines
    }

    pub fn finish(self) -> Option<String> {
        let rest = String::from_utf8_lossy(&self.buf).trim().to_string();
        (!rest.is_empty()).then_some(rest)
    }
}

/// Appelle `on_line` pour chaque ligne. `Ok(true)` arrête la lecture.
pub async fn for_each_line(
    resp: reqwest::Response,
    mut on_line: impl FnMut(&str) -> Result<bool, ProviderError> + Send,
) -> Result<(), ProviderError> {
    let mut stream = resp.bytes_stream();
    let mut lines = LineBuffer::default();
    while let Some(chunk) = stream.next().await {
        for line in lines.push(&chunk.map_err(|e| match network(e) {
            ProviderError::Network(m) => ProviderError::Stream(m),
            other => other,
        })?) {
            if on_line(&line)? {
                return Ok(());
            }
        }
    }
    if let Some(rest) = lines.finish() {
        on_line(&rest)?;
    }
    Ok(())
}

/// Appelle `on_data` pour chaque évènement SSE. `Ok(true)` arrête la lecture.
pub async fn for_each_event(
    resp: reqwest::Response,
    mut on_data: impl FnMut(&str) -> Result<bool, ProviderError> + Send,
) -> Result<(), ProviderError> {
    let mut data = String::new();
    let mut done = false;
    for_each_line(resp, |line| {
        if line.is_empty() {
            if !data.is_empty() {
                done = on_data(&std::mem::take(&mut data))?;
            }
        } else if let Some(rest) = line.strip_prefix("data:") {
            if !data.is_empty() {
                data.push('\n');
            }
            data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
        }
        Ok(done)
    })
    .await?;
    if !done && !data.is_empty() {
        on_data(&data)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ne_coupe_pas_les_accents() {
        let bytes = "data: déjà\r\nfin".as_bytes();
        let mut b = LineBuffer::default();
        let mut out = vec![];
        for byte in bytes {
            out.extend(b.push(&[*byte]));
        }
        assert_eq!(out, ["data: déjà"]);
        assert_eq!(b.finish().as_deref(), Some("fin"));
    }
}
