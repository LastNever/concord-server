use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine;
use chrono::{DateTime, TimeZone, Utc};
use rand::RngCore;
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, SanType};
use serde::Serialize;
use uuid::Uuid;
use x25519_dalek::{PublicKey, StaticSecret};
use x509_parser::extensions::GeneralName;
use x509_parser::pem::parse_x509_pem;

#[derive(Debug, Clone, Serialize)]
pub struct RealityKeypair {
    #[serde(rename = "privateKey")]
    pub private_key: String,
    #[serde(rename = "publicKey")]
    pub public_key: String,
    #[serde(rename = "shortId")]
    pub short_id: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CertInfo {
    pub subject: String,
    pub issuer: String,
    pub sans: Vec<String>,
    #[serde(rename = "notBefore")]
    pub not_before: Option<DateTime<Utc>>,
    #[serde(rename = "notAfter")]
    pub not_after: Option<DateTime<Utc>>,
    #[serde(rename = "daysRemaining")]
    pub days_remaining: i64,
    #[serde(rename = "isSelfSigned")]
    pub is_self_signed: bool,
    pub expired: bool,
    #[serde(rename = "isWildcard")]
    pub is_wildcard: bool,
    #[serde(rename = "wildcardBase")]
    pub wildcard_base: String,
}

/// Generate an X25519 keypair encoded in base64 RawURLEncoding (no padding),
/// matching Concord & Xray / sing-box Reality format.
pub fn generate_reality_keypair() -> RealityKeypair {
    let mut raw = [0u8; 32];
    rand::thread_rng().fill_bytes(&mut raw);
    // Clamp per RFC 7748 so private/public bytes match Go's curve25519 / Xray exactly
    raw[0] &= 248;
    raw[31] &= 127;
    raw[31] |= 64;

    let secret = StaticSecret::from(raw);
    let public = PublicKey::from(&secret);

    RealityKeypair {
        private_key: URL_SAFE_NO_PAD.encode(secret.to_bytes()),
        public_key: URL_SAFE_NO_PAD.encode(public.as_bytes()),
        short_id: generate_short_id(8),
    }
}

/// Derive the X25519 public key from a RawURLEncoding base64 private key.
pub fn derive_reality_public_key(private_key_b64: &str) -> Result<String, String> {
    let trimmed = private_key_b64.trim().trim_end_matches('=');
    let bytes = URL_SAFE_NO_PAD
        .decode(trimmed)
        .or_else(|_| STANDARD.decode(private_key_b64.trim()))
        .map_err(|e| format!("invalid base64 private key: {e}"))?;
    let arr: [u8; 32] = bytes
        .try_into()
        .map_err(|_| "Reality private key must be exactly 32 bytes".to_string())?;
    let secret = StaticSecret::from(arr);
    let public = PublicKey::from(&secret);
    Ok(URL_SAFE_NO_PAD.encode(public.as_bytes()))
}

pub fn generate_short_id(byte_len: usize) -> String {
    let clamped = byte_len.clamp(4, 8);
    let mut buf = vec![0u8; clamped];
    rand::thread_rng().fill_bytes(&mut buf);
    hex::encode(buf)
}

pub fn generate_uuid() -> String {
    Uuid::new_v4().to_string()
}

pub fn generate_ss2022_key(cipher: &str) -> String {
    let len = if cipher.contains("128") { 16 } else { 32 };
    let mut buf = vec![0u8; len];
    rand::thread_rng().fill_bytes(&mut buf);
    STANDARD.encode(buf)
}

/// Generate a self-signed ECDSA P-256 TLS certificate (PEM cert + PEM key)
/// suitable for Hysteria2 / TUIC / AnyTLS quick start without a CA.
pub fn generate_self_signed_cert(domain: &str) -> Result<(String, String), String> {
    generate_self_signed_cert_with_sans(domain, &[])
}

/// Like generate_self_signed_cert, plus extra SANs (domains or IPs).
/// Panel self-signed certs include the public IP + localhost so IP access
/// gets a name-matching cert (mode A: no domain).
pub fn generate_self_signed_cert_with_sans(
    domain: &str,
    extra_sans: &[String],
) -> Result<(String, String), String> {
    let clean = domain.trim();
    if clean.is_empty() {
        return Err("domain cannot be empty".to_string());
    }
    let mut params = CertificateParams::new(vec![clean.to_string()])
        .map_err(|e| format!("create cert params: {e}"))?;
    let mut dn = DistinguishedName::new();
    dn.push(DnType::CommonName, clean);
    dn.push(DnType::OrganizationName, "Concord Server Self-Signed");
    params.distinguished_name = dn;
    let now = rcgen::date_time_ymd(
        Utc::now().format("%Y").to_string().parse().unwrap_or(2026),
        Utc::now().format("%m").to_string().parse().unwrap_or(1),
        Utc::now().format("%d").to_string().parse().unwrap_or(1),
    );
    let ten_years = rcgen::date_time_ymd(
        Utc::now().format("%Y").to_string().parse::<i32>().unwrap_or(2026) + 10,
        Utc::now().format("%m").to_string().parse().unwrap_or(1),
        Utc::now().format("%d").to_string().parse().unwrap_or(1),
    );
    params.not_before = now;
    params.not_after = ten_years;
    let mut sans: Vec<SanType> = Vec::new();
    let mut push_san = |name: &str, sans: &mut Vec<SanType>| {
        if let Ok(ip) = name.parse() {
            sans.push(SanType::IpAddress(ip));
        } else if let Ok(dns) = name.to_string().try_into() {
            sans.push(SanType::DnsName(dns));
        }
    };
    push_san(clean, &mut sans);
    for extra in extra_sans {
        let e = extra.trim();
        if !e.is_empty() && e != clean {
            push_san(e, &mut sans);
        }
    }
    if !sans.is_empty() {
        params.subject_alt_names = sans;
    }

    let key_pair = KeyPair::generate().map_err(|e| format!("generate keypair: {e}"))?;
    let cert = params
        .self_signed(&key_pair)
        .map_err(|e| format!("sign certificate: {e}"))?;

    Ok((cert.pem(), key_pair.serialize_pem()))
}

/// Parse the leaf X.509 certificate from a PEM chain purely in Rust.
pub fn inspect_cert_pem(cert_pem: &[u8]) -> Result<CertInfo, String> {
    let (_, pem) = parse_x509_pem(cert_pem)
        .map_err(|e| format!("parse PEM certificate: {e}"))?;
    let cert = pem
        .parse_x509()
        .map_err(|e| format!("parse X.509 certificate: {e}"))?;

    let subject = cert
        .subject()
        .iter_common_name()
        .next()
        .and_then(|cn| cn.as_str().ok())
        .map(String::from)
        .unwrap_or_else(|| cert.subject().to_string());

    let issuer = cert
        .issuer()
        .iter_common_name()
        .next()
        .and_then(|cn| cn.as_str().ok())
        .map(String::from)
        .unwrap_or_else(|| cert.issuer().to_string());

    let mut sans = Vec::new();
    if let Ok(Some(ext)) = cert.subject_alternative_name() {
        for name in &ext.value.general_names {
            match name {
                GeneralName::DNSName(dns) => sans.push((*dns).to_string()),
                GeneralName::IPAddress(ip) => {
                    if ip.len() == 4 {
                        sans.push(format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]));
                    } else if ip.len() == 16 {
                        let arr: [u8; 16] = (*ip).try_into().unwrap();
                        sans.push(std::net::Ipv6Addr::from(arr).to_string());
                    }
                }
                _ => {}
            }
        }
    }

    let nb_ts = cert.validity().not_before.timestamp();
    let na_ts = cert.validity().not_after.timestamp();
    let not_before = Utc.timestamp_opt(nb_ts, 0).single();
    let not_after = Utc.timestamp_opt(na_ts, 0).single();

    let now = Utc::now().timestamp();
    let days_remaining = (na_ts - now) / 86_400;
    let expired = now >= na_ts;
    let is_self_signed = cert.subject() == cert.issuer();

    let wildcard_base = sans
        .iter()
        .find_map(|s| s.trim().strip_prefix("*.").map(|b| b.to_ascii_lowercase()))
        .or_else(|| {
            subject
                .trim()
                .strip_prefix("*.")
                .map(|b| b.to_ascii_lowercase())
        })
        .unwrap_or_default();
    let is_wildcard = !wildcard_base.is_empty();

    Ok(CertInfo {
        subject,
        issuer,
        sans,
        not_before,
        not_after,
        days_remaining,
        is_self_signed,
        expired,
        is_wildcard,
        wildcard_base,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_reality_keypair_roundtrip() {
        let kp = generate_reality_keypair();
        assert_eq!(kp.short_id.len(), 16);
        let derived = derive_reality_public_key(&kp.private_key).unwrap();
        assert_eq!(derived, kp.public_key);

        // RFC 7748 §6.1 vector (same vector used by concord-net/concord server_interop tests)
        assert_eq!(
            derive_reality_public_key("dwdtCnMYpX08FsFyUbJmRd9ML4frwJkqsXf7pR25LCo").unwrap(),
            "hSDwCYkwp1R0i33ctD73Wg2_Og0mOBr066SpjqqbTmo"
        );
    }

    #[test]
    fn test_self_signed_and_inspect() {
        let (cert_pem, key_pem) = generate_self_signed_cert("example.com").unwrap();
        assert!(cert_pem.contains("BEGIN CERTIFICATE"));
        assert!(key_pem.contains("BEGIN PRIVATE KEY"));
        let info = inspect_cert_pem(cert_pem.as_bytes()).unwrap();
        assert_eq!(info.subject, "example.com");
        assert!(info.sans.contains(&"example.com".to_string()));
        assert!(info.is_self_signed);
        assert!(!info.expired);
    }
}
