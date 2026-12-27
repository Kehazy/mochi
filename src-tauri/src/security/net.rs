//! Accès web de l'agent. Le client public refuse le réseau local, y compris après une redirection
//! ou une résolution DNS trompeuse.

use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    time::Duration,
};
use url::Url;

fn public_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_multicast()
        || ip.is_broadcast()
        || ip.is_documentation()
        || a == 0
        || a >= 240
        || (a == 100 && (64..128).contains(&b))
        || (a == 198 && (b == 18 || b == 19))
        || (a == 192 && b == 0 && c == 0))
}

fn public_v6(ip: Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return public_v4(v4);
    }
    // Seul 2000::/3 est routable publiquement ; 2002::/16 et 64:ff9b::/96 encapsulent de l'IPv4.
    let s = ip.segments();
    (s[0] & 0xe000) == 0x2000 && s[0] != 0x2002 && !(s[0] == 0x2001 && (s[1] == 0 || s[1] == 0xdb8))
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => public_v4(v),
        IpAddr::V6(v) => public_v6(v),
    }
}

/// Contrôle l'URL elle-même. Les noms de domaine sont contrôlés à la résolution.
pub fn check_public_url(raw: &str) -> Result<Url, String> {
    let url = Url::parse(raw.trim()).map_err(|_| trf!("URL invalide : {raw}", "Invalid URL: {raw}"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(tr!("Seules les adresses http et https sont acceptées.", "Only http and https addresses are accepted.").into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(tr!("Les identifiants dans l'URL ne sont pas acceptés.", "Credentials in the URL are not accepted.").into());
    }
    let ok = match url.host() {
        Some(url::Host::Ipv4(ip)) => public_v4(ip),
        Some(url::Host::Ipv6(ip)) => public_v6(ip),
        Some(url::Host::Domain(d)) => {
            let d = d.trim_end_matches('.').to_lowercase();
            d != "localhost" && !d.ends_with(".localhost") && !d.ends_with(".local") && !d.ends_with(".internal")
        }
        None => false,
    };
    if ok { Ok(url) } else { Err(tr!("Adresse locale ou privée refusée.", "Local or private address refused.").into()) }
}

struct PublicResolver;

impl Resolve for PublicResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let found: Vec<SocketAddr> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
            let public: Vec<SocketAddr> = found.into_iter().filter(|a| is_public(a.ip())).collect();
            if public.is_empty() {
                return Err(tr!("adresse locale ou privée refusée", "local or private address refused").into());
            }
            Ok(Box::new(public.into_iter()) as Addrs)
        })
    }
}

pub fn public_client() -> reqwest::Client {
    reqwest::Client::builder()
        .dns_resolver(std::sync::Arc::new(PublicResolver))
        // Un proxy résoudrait les noms à notre place et contournerait le contrôle.
        .no_proxy()
        .timeout(Duration::from_secs(30))
        .redirect(reqwest::redirect::Policy::custom(|a| {
            if a.previous().len() > 5 {
                a.error(tr!("trop de redirections", "too many redirects"))
            } else if check_public_url(a.url().as_str()).is_err() {
                a.error(tr!("redirection vers une adresse locale refusée", "redirect to a local address refused"))
            } else {
                a.follow()
            }
        }))
        .user_agent(concat!("Mozilla/5.0 (compatible; MOCHI/", env!("CARGO_PKG_VERSION"), ")"))
        .build()
        .expect("client HTTP")
}

/// Client des connecteurs et requêtes API confirmées : réseau local permis, redirections non suivies.
pub fn api_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("MOCHI/", env!("CARGO_PKG_VERSION")))
        .build()
        .expect("client HTTP")
}

/// Lit au plus `max` octets du corps.
pub async fn read_limited(resp: reqwest::Response, max: usize) -> Result<(Vec<u8>, bool), String> {
    use futures_util::StreamExt;
    let mut out = vec![];
    let mut stream = resp.bytes_stream();
    while let Some(chunk) = stream.next().await {
        out.extend_from_slice(&chunk.map_err(|e| e.without_url().to_string())?);
        if out.len() >= max {
            out.truncate(max);
            return Ok((out, true));
        }
    }
    Ok((out, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuse_le_reseau_local() {
        for bad in [
            "http://127.0.0.1", "http://localhost:8080", "http://192.168.1.1", "http://169.254.169.254/latest",
            "http://[::1]/", "http://[::ffff:10.0.0.1]/", "http://2130706433/", "file:///c:/x", "https://a:b@exemple.com",
        ] {
            assert!(check_public_url(bad).is_err(), "{bad}");
        }
        assert!(check_public_url("https://www.rust-lang.org/fr").is_ok());
    }

    #[tokio::test]
    async fn le_dns_ne_contourne_pas() {
        // « localhost » passe ici directement par le résolveur, sans le contrôle d'URL.
        let e = public_client().get("http://localhost:9/").send().await.unwrap_err();
        assert!(format!("{e:?}").contains("privée"), "{e:?}");
    }
}
