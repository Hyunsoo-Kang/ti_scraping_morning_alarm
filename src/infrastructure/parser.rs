use anyhow::{Result, anyhow};
use reqwest::Url;
use scraper::{Html, Selector};

use crate::domain::{Article, Selectors};

pub fn parse_feed(xml: &str) -> Result<Vec<Article>> {
    let first_paragraph = Selector::parse("li, p").map_err(|error| anyhow!("{error}"))?;
    Ok(feed_rs::parser::parse(xml.as_bytes())?
        .entries
        .into_iter()
        .map(|entry| {
            let title =
                entry.title.map(|title| title.content.trim().to_owned()).unwrap_or_default();
            let body = entry
                .content
                .and_then(|content| content.body)
                .or(entry.summary.map(|summary| summary.content))
                .unwrap_or_default();
            let body = Html::parse_fragment(&body);
            let summary = body
                .select(&first_paragraph)
                .next()
                .unwrap_or(body.root_element())
                .text()
                .collect::<String>()
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ");
            Article {
                url: entry.links.into_iter().next().map(|link| link.href).unwrap_or_default(),
                // 본문이 제목과 같은 글은 같은 말을 두 번 보여주지 않는다.
                summary: if summary == title { String::new() } else { summary },
                title,
                body: body
                    .root_element()
                    .text()
                    .flat_map(str::split_whitespace)
                    .collect::<Vec<_>>()
                    .join(" "),
                category: None,
            }
        })
        .collect())
}

pub fn parse_html(html: &str, page_url: &str, selectors: &Selectors) -> Result<Vec<Article>> {
    let selector =
        |css: &str| Selector::parse(css).map_err(|error| anyhow!("잘못된 선택자 '{css}': {error}"));
    let base = Url::parse(page_url)?;
    let item = selector(&selectors.item)?;
    let title = selector(&selectors.title)?;
    let link = selector(&selectors.link)?;

    Ok(Html::parse_document(html)
        .select(&item)
        .map(|element| Article {
            title: element
                .select(&title)
                .next()
                .map(|e| {
                    e.text().collect::<String>().split_whitespace().collect::<Vec<_>>().join(" ")
                })
                .unwrap_or_default(),
            url: element
                .select(&link)
                .next()
                .and_then(|e| base.join(e.value().attr("href")?).ok())
                .map(String::from)
                .unwrap_or_default(),
            summary: String::new(),
            body: String::new(),
            category: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_feed_titles_and_links() {
        let xml = "<feed xmlns='http://www.w3.org/2005/Atom'><title>t</title><id>f</id>\
            <entry><id>1</id><title><![CDATA[가 & 나]]></title>\
            <link rel='alternate' href='https://example.com/?id=1&amp;a=b'/>\
            <content type='html'><![CDATA[<ul><li>첫 <b>요약</b></li><li>둘째</li></ul>]]></content></entry>\
            <entry><id>2</id><title>같음</title><link href='https://example.com/2'/>\
            <content type='html'>같음</content></entry></feed>";
        let expected = [
            ("가 & 나", "https://example.com/?id=1&a=b", "첫 요약", "첫 요약 둘째"),
            ("같음", "https://example.com/2", "", "같음"),
        ]
        .map(|(title, url, summary, body)| Article {
            title: title.into(),
            url: url.into(),
            summary: summary.into(),
            body: body.into(),
            category: None,
        });
        assert_eq!(parse_feed(xml).unwrap(), expected);
        assert!(parse_feed("<html></html>").is_err());
    }

    #[test]
    fn parses_html_with_absolute_links() {
        let mut selectors = Selectors { item: "li".into(), title: "b".into(), link: "a".into() };
        let html = "<li><b> 가\n  나 </b><a href='/p/1'>x</a></li><li></li>";
        let articles = parse_html(html, "https://example.com/list/", &selectors).unwrap();
        let expected =
            [("가 나", "https://example.com/p/1"), ("", "")].map(|(title, url)| Article {
                title: title.into(),
                url: url.into(),
                summary: String::new(),
                body: String::new(),
                category: None,
            });
        assert_eq!(articles, expected);

        selectors.item = "li[".into();
        assert!(parse_html(html, "https://example.com/", &selectors).is_err());
    }
}
