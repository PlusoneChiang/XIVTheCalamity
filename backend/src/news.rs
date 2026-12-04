use anyhow::{Result, ensure};
use regex::{Captures, Regex};
use reqwest::{Url, blocking::Client};
use serde_json::{Value, json};
use std::{collections::HashSet, io::Read, sync::LazyLock, time::Duration};

const SOURCE: &str = "https://user-cdn.ffxiv.com.tw/news/251115/launcher_left.html";
const MORE: &str = "https://www.ffxiv.com.tw/web/news/news_list.aspx";
static BANNERS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<div\s+[^>]*class\s*=\s*["'][^"']*swiper-slide[^"']*["'][^>]*>\s*<a\s+[^>]*href\s*=\s*["'](?P<url>[^"']+)["'][^>]*>\s*<img\s+[^>]*src\s*=\s*["'](?P<image>[^"']+)["']"#).unwrap()
});
static ITEMS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)<div\s+[^>]*class\s*=\s*["']item["'][^>]*>\s*<div\s+[^>]*class\s*=\s*["']publish_date["'][^>]*>(?P<date>[^<]+)</div>.*?<div\s+[^>]*class\s*=\s*["'][^"']*type\s+(?P<category>event|update|maintain|other)\b[^"']*["'][^>]*>.*?<div\s+[^>]*class\s*=\s*["'][^"']*title[^"']*["'][^>]*>(?P<badges>.*?)<a\s+[^>]*href\s*=\s*["'](?P<url>[^"']+)["'][^>]*>(?P<title>.*?)</a>"#).unwrap()
});
static PINNED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)<span\b[^>]*class\s*=\s*["'][^"']*\btop\b[^"']*["']"#).unwrap()
});
static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]*>").unwrap());
static ENTITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"&(#(?:x[0-9a-fA-F]+|[0-9]+)|amp|lt|gt|quot|apos|nbsp);").unwrap()
});

pub fn official_web(url: &Url) -> bool {
    let host = url.host_str().unwrap_or("");
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (host == "ffxiv.com.tw" || host.ends_with(".ffxiv.com.tw"))
}

fn decode(text: &str) -> String {
    ENTITY
        .replace_all(text, |c: &Captures<'_>| match &c[1] {
            "amp" => "&".into(),
            "lt" => "<".into(),
            "gt" => ">".into(),
            "quot" => "\"".into(),
            "apos" => "'".into(),
            "nbsp" => "\u{a0}".into(),
            value => {
                let number = if let Some(hex) = value.strip_prefix("#x") {
                    u32::from_str_radix(hex, 16)
                } else {
                    value[1..].parse()
                };
                number
                    .ok()
                    .and_then(char::from_u32)
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| c[0].to_owned())
            }
        })
        .into_owned()
}

fn parse(html: &str) -> Result<Value> {
    let banners: Vec<_> = BANNERS
        .captures_iter(html)
        .filter_map(|c| {
            let url = decode(&c["url"]);
            let image = decode(&c["image"]);
            let image_url = Url::parse(&image).ok()?;
            (official_web(&Url::parse(&url).ok()?)
                && official_web(&image_url)
                && image_url.host_str() == Some("file.ffxiv.com.tw"))
            .then(|| json!({"url":url,"imageUrl":image}))
        })
        .take(10)
        .collect();
    let mut seen = HashSet::new();
    let items: Vec<_> = ITEMS.captures_iter(html).filter_map(|c| {
        let title = decode(&TAG.replace_all(&c["title"], ""));
        let url = decode(&c["url"]);
        if title.trim().is_empty() || !official_web(&Url::parse(&url).ok()?) || !seen.insert(url.clone()) { return None; }
        let category = match c["category"].to_ascii_lowercase().as_str() {
            "event" => "活動", "update" => "更新", "maintain" => "維護", _ => "其他"
        };
        Some(json!({"url":url,"title":title.trim(),"date":c["date"].trim(),"category":category,"isPinned":PINNED.is_match(&c["badges"])}))
    }).take(100).collect();
    ensure!(
        !banners.is_empty() && !items.is_empty(),
        "官方公告資料不完整"
    );
    Ok(json!({"banners":banners,"items":items,"moreUrl":MORE}))
}

pub fn fetch(client: &Client) -> Result<Value> {
    let response = client
        .get(SOURCE)
        .timeout(Duration::from_secs(15))
        .send()?
        .error_for_status()?;
    let mut html = String::new();
    response.take(1_000_001).read_to_string(&mut html)?;
    ensure!(html.len() <= 1_000_000, "官方公告資料過大");
    parse(&html)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_verified_links_and_decodes_text() {
        let html = r#"<div class="swiper-slide"><a href="https://www.ffxiv.com.tw/news"><img src="https://file.ffxiv.com.tw/x.png"></a></div>
        <div class="item"><div class="publish_date">12/04</div><div class="type update"></div><div class="title"><span class="top"></span><a href="https://www.ffxiv.com.tw/patch">更新 &amp; <em>修正</em></a></div>"#;
        let result = parse(html).unwrap();
        assert_eq!(result["items"][0]["title"], "更新 & 修正");
        assert_eq!(result["items"][0]["isPinned"], true);
        assert!(parse(&html.replace("www.ffxiv.com.tw", "ffxiv.com.tw.invalid")).is_err());
    }
}
