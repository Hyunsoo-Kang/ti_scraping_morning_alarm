use serde::Deserialize;

/// HTML에서 글을 찾는 CSS 선택자. title과 link는 item 안에서 찾는다.
#[derive(Debug, Deserialize)]
pub struct Selectors {
    pub item: String,
    pub title: String,
    pub link: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Source {
    Feed,
    Static(Selectors),
    Browser(Selectors),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Category {
    pub name: String,
    /// "#RRGGBB"
    pub color: String,
    /// 맨 앞에 보내는 분류
    #[serde(default)]
    pub pinned: bool,
    /// 요약 대신 무엇인지 설명하는 소개문을 보여주는 분류
    #[serde(default)]
    pub introduce: bool,
    pub keywords: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    pub name: String,
    pub url: String,
    pub limit: usize,
    /// 어느 분류에도 맞지 않는 글은 보내지 않는다. 비어 있으면 모두 보낸다.
    #[serde(default)]
    pub categories: Vec<Category>,
    pub source: Source,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Article {
    pub title: String,
    pub url: String,
    /// 요약이 없는 글은 빈 문자열
    pub summary: String,
    /// AI가 참고하는 본문 전체. 없으면 빈 문자열
    pub body: String,
    pub category: Option<Category>,
}

pub struct Digest {
    pub summary: String,
    /// (글 순번, 소개문)
    pub introductions: Vec<(usize, String)>,
}
