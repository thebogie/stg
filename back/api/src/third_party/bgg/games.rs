// BGG XML/JSON response DTOs are deserialized by serde; compiler reports them as "never constructed"
#![allow(dead_code)]

use anyhow::Result;
use serde::{Deserialize, Serialize};
use shared::models::game::Game;
use std::env;

#[derive(Debug, Serialize, Deserialize)]
struct BGGSearchResponse {
    items: Vec<BGGSearchItem>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGSearchItem {
    #[serde(rename = "type")]
    item_type: String,
    id: BGGId,
    name: BGGName,
    yearpublished: Option<BGGYearPublished>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGId {
    #[serde(rename = "value")]
    id: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGName {
    #[serde(rename = "value")]
    name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGYearPublished {
    #[serde(rename = "value")]
    year: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGThingResponse {
    items: Vec<BGGThingItem>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGThingItem {
    #[serde(rename = "type")]
    item_type: String,
    id: String,
    name: Vec<BGGThingName>,
    description: Option<String>,
    yearpublished: Option<BGGYearPublished>,
    minplayers: Option<BGGMinPlayers>,
    maxplayers: Option<BGGMaxPlayers>,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGThingName {
    #[serde(rename = "type")]
    name_type: String,
    #[serde(rename = "value")]
    name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGMinPlayers {
    #[serde(rename = "value")]
    min: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct BGGMaxPlayers {
    #[serde(rename = "value")]
    max: String,
}

#[derive(Clone)]
pub struct BGGService {
    api_url: String,
    api_token: Option<String>,
    client: reqwest::Client,
}

impl BGGService {
    pub fn new() -> Result<Self> {
        let api_url = env::var("BGG_API_URL")
            .unwrap_or_else(|_| "https://boardgamegeek.com/xmlapi2".to_string());
        let api_token = env::var("BGG_API_TOKEN")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        Ok(Self {
            api_url,
            api_token,
            client: reqwest::Client::new(),
        })
    }

    pub fn new_with_config(config: &crate::config::BGGConfig) -> Self {
        Self {
            api_url: config.api_url.clone(),
            api_token: config
                .api_token
                .as_ref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            client: reqwest::Client::new(),
        }
    }

    pub fn new_with_url(api_url: String) -> Self {
        Self {
            api_url,
            api_token: None,
            client: reqwest::Client::new(),
        }
    }

    /// Build a request with Authorization header if token is available
    fn build_request(&self, method: reqwest::Method, url: &str) -> reqwest::RequestBuilder {
        let mut request = self.client.request(method, url);

        if let Some(token) = self.api_token.as_deref().filter(|t| !t.is_empty()) {
            request = request.header("Authorization", format!("Bearer {}", token));
        }

        request
    }

    pub async fn search_games(&self, query: &str) -> Result<Vec<Game>> {
        log::info!("Searching BGG API for query: '{}'", query);

        // Don't search if query is empty or too short
        if query.trim().is_empty() || query.trim().len() < 2 {
            log::info!("Query too short or empty, returning empty results");
            return Ok(Vec::new());
        }

        let search_url = format!("{}/search", self.api_url);
        let params = [
            ("query", query.trim()),
            ("type", "boardgame"),
            ("exact", "0"), // Allow partial matches
        ];

        log::info!("BGG API URL: {}", search_url);
        log::info!("BGG API params: {:?}", params);

        let response = self
            .build_request(reqwest::Method::GET, &search_url)
            .query(&params)
            .send()
            .await?;

        log::info!("BGG API response status: {}", response.status());

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG Search API request failed: {}",
                response.status()
            ));
        }

        let response_text = response.text().await?;
        log::info!(
            "BGG search response length: {} characters",
            response_text.len()
        );
        log::info!(
            "BGG search response preview: {}",
            &response_text[..response_text.len().min(500)]
        );

        // Parse XML response
        let doc = roxmltree::Document::parse(&response_text)
            .map_err(|e| anyhow::anyhow!("Failed to parse BGG XML response: {}", e))?;

        let root = doc.root_element();
        if root.tag_name().name() != "items" {
            return Err(anyhow::anyhow!(
                "Unexpected root element: {}",
                root.tag_name().name()
            ));
        }

        let mut games = Vec::new();

        for item in root.children().filter(|n| n.is_element()) {
            if item.tag_name().name() != "item" {
                continue;
            }

            let id = item
                .attribute("id")
                .ok_or_else(|| anyhow::anyhow!("Missing id attribute"))?;

            let name_elem = item
                .children()
                .find(|n| n.is_element() && n.tag_name().name() == "name")
                .ok_or_else(|| anyhow::anyhow!("Missing name element"))?;

            let name = name_elem
                .attribute("value")
                .ok_or_else(|| anyhow::anyhow!("Missing name value"))?;

            let year_published = item
                .children()
                .find(|n| n.is_element() && n.tag_name().name() == "yearpublished")
                .and_then(|n| n.attribute("value"))
                .and_then(|s| s.parse::<i32>().ok());

            // Client-side filtering: only include games that actually match the query
            let query_lower = query.trim().to_lowercase();
            let name_lower = name.to_lowercase();

            if name_lower.contains(&query_lower) || query_lower.contains(&name_lower) {
                log::info!(
                    "Parsed BGG game: {} (ID: {}, Year: {:?}) - MATCHES QUERY",
                    name,
                    id,
                    year_published
                );

                // Parse the ID as an integer
                let bgg_id_int = id
                    .parse::<i32>()
                    .map_err(|e| anyhow::anyhow!("Invalid BGG ID format: {}", e))?;

                // Create a Game object with BGG source
                let game = Game {
                    id: format!("bgg_{}", id), // Use BGG ID as local ID
                    rev: String::new(),        // No revision for external games
                    name: name.to_string(),
                    year_published,
                    bgg_id: Some(bgg_id_int),
                    description: None, // We'll get this from details if needed
                    source: shared::models::game::GameSource::BGG,
                };

                games.push(game);
            } else {
                log::debug!(
                    "Skipping BGG game: {} (ID: {}, Year: {:?}) - DOES NOT MATCH QUERY",
                    name,
                    id,
                    year_published
                );
            }
        }

        log::info!(
            "BGG API returned {} games for query '{}'",
            games.len(),
            query
        );
        Ok(games)
    }

    fn xmlapi2_base(&self) -> String {
        bgg_xmlapi2_base(&self.api_url)
    }

    /// Published player count and play time from the BGG thing record.
    /// XML API now requires a token; the public geekdo JSON record is the fallback.
    pub async fn fetch_play_facts(&self, bgg_id: i32) -> Result<BggPlayFacts> {
        match self.fetch_play_facts_xml(bgg_id).await {
            Ok(facts) => Ok(facts),
            Err(xml_err) => {
                log::info!(
                    "BGG XML play facts unavailable for {}: {}; trying geekdo JSON",
                    bgg_id,
                    xml_err
                );
                self.fetch_play_facts_json(bgg_id).await.map_err(|json_err| {
                    anyhow::anyhow!(
                        "BGG play facts failed (xml: {}; json: {})",
                        xml_err,
                        json_err
                    )
                })
            }
        }
    }

    async fn fetch_play_facts_xml(&self, bgg_id: i32) -> Result<BggPlayFacts> {
        let thing_url = format!("{}/thing", self.xmlapi2_base());
        let id_str = bgg_id.to_string();
        let params = [("id", id_str.as_str())];
        let response = self
            .build_request(reqwest::Method::GET, &thing_url)
            .query(&params)
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG Thing API request failed: {}",
                response.status()
            ));
        }
        let response_text = response.text().await?;
        parse_play_facts(&response_text)
    }

    async fn fetch_play_facts_json(&self, bgg_id: i32) -> Result<BggPlayFacts> {
        let response = self
            .client
            .get("https://api.geekdo.com/api/geekitems")
            .query(&[
                ("objectid", bgg_id.to_string()),
                ("objecttype", "thing".to_string()),
            ])
            .header("User-Agent", "STG/0.2 (club contest log)")
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG geekdo JSON request failed: {}",
                response.status()
            ));
        }
        let response_text = response.text().await?;
        parse_play_facts_json(&response_text)
    }

    /// Resolve a BGG id to its base game. Expansions carry an inbound `boardgameexpansion` link.
    pub async fn resolve_base_bgg_id(&self, bgg_id: i32) -> Result<(i32, bool)> {
        let thing_url = format!("{}/thing", self.xmlapi2_base());
        let id_str = bgg_id.to_string();
        let params = [("id", id_str.as_str())];
        let response = self
            .build_request(reqwest::Method::GET, &thing_url)
            .query(&params)
            .send()
            .await?;
        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG Thing API request failed: {}",
                response.status()
            ));
        }
        let response_text = response.text().await?;
        parse_base_bgg_id(&response_text, bgg_id)
    }

    pub async fn get_game_details(&self, bgg_id: &str) -> Result<Option<Game>> {
        log::info!("Getting BGG game details for ID: {}", bgg_id);

        let thing_url = format!("{}/thing", self.api_url);
        let params = [("id", bgg_id), ("stats", "1")];

        let response = self
            .build_request(reqwest::Method::GET, &thing_url)
            .query(&params)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG Thing API request failed: {}",
                response.status()
            ));
        }

        let response_text = response.text().await?;
        log::debug!("BGG thing response: {}", response_text);

        // Parse XML response (simplified - in practice you'd use an XML parser)
        // For now, we'll return None and log that we need XML parsing
        log::warn!("BGG API returns XML, need to implement XML parsing");

        Ok(None)
    }

    pub async fn get_popular_games(&self) -> Result<Vec<Game>> {
        log::info!("Getting popular games from BGG API");

        let hot_url = format!("{}/hot", self.api_url);
        let params = [("type", "boardgame")];

        let response = self
            .build_request(reqwest::Method::GET, &hot_url)
            .query(&params)
            .send()
            .await?;

        if !response.status().is_success() {
            return Err(anyhow::anyhow!(
                "BGG Hot API request failed: {}",
                response.status()
            ));
        }

        let response_text = response.text().await?;
        log::debug!("BGG hot response: {}", response_text);

        // Parse XML response (simplified - in practice you'd use an XML parser)
        // For now, we'll return an empty vector and log that we need XML parsing
        log::warn!("BGG API returns XML, need to implement XML parsing");

        Ok(Vec::new())
    }
}

/// Player count and play time published on a BGG thing record.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BggPlayFacts {
    pub min_players: Option<i32>,
    pub max_players: Option<i32>,
    pub min_play_minutes: Option<i32>,
    pub max_play_minutes: Option<i32>,
}

fn positive_attr(node: roxmltree::Node<'_, '_>, attr: &str) -> Option<i32> {
    node.attribute(attr)
        .and_then(|s| s.parse::<i32>().ok())
        .filter(|n| *n > 0)
}

pub fn bgg_xmlapi2_base(api_url: &str) -> String {
    let trimmed = api_url.trim().trim_end_matches('/');
    if let Some(idx) = trimmed.find("/xmlapi2") {
        return trimmed[..idx + "/xmlapi2".len()].to_string();
    }
    if trimmed.contains("geekdo.com") || trimmed.contains("boardgamegeek.com") {
        return "https://boardgamegeek.com/xmlapi2".to_string();
    }
    if trimmed.is_empty() {
        return "https://boardgamegeek.com/xmlapi2".to_string();
    }
    trimmed.to_string()
}

pub fn parse_play_facts(xml: &str) -> Result<BggPlayFacts> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|e| anyhow::anyhow!("Failed to parse BGG thing XML: {}", e))?;
    let item = doc
        .descendants()
        .find(|n| n.has_tag_name("item"))
        .ok_or_else(|| anyhow::anyhow!("BGG thing XML missing item"))?;

    let min_players = item
        .children()
        .find(|n| n.has_tag_name("minplayers"))
        .and_then(|n| positive_attr(n, "value"));
    let max_players = item
        .children()
        .find(|n| n.has_tag_name("maxplayers"))
        .and_then(|n| positive_attr(n, "value"));
    let playing_time = item
        .children()
        .find(|n| n.has_tag_name("playingtime"))
        .and_then(|n| positive_attr(n, "value"));
    let min_play_minutes = item
        .children()
        .find(|n| n.has_tag_name("minplaytime"))
        .and_then(|n| positive_attr(n, "value"))
        .or(playing_time);
    let max_play_minutes = item
        .children()
        .find(|n| n.has_tag_name("maxplaytime"))
        .and_then(|n| positive_attr(n, "value"))
        .or(playing_time);

    Ok(BggPlayFacts {
        min_players,
        max_players,
        min_play_minutes,
        max_play_minutes,
    })
}

fn json_positive_i32(item: &serde_json::Value, key: &str) -> Option<i32> {
    match item.get(key) {
        Some(serde_json::Value::Number(n)) => n.as_i64().and_then(|v| i32::try_from(v).ok()),
        Some(serde_json::Value::String(s)) => s.parse::<i32>().ok(),
        _ => None,
    }
    .filter(|n| *n > 0)
}

pub fn parse_play_facts_json(json: &str) -> Result<BggPlayFacts> {
    let value: serde_json::Value = serde_json::from_str(json)
        .map_err(|e| anyhow::anyhow!("Failed to parse BGG geekdo JSON: {}", e))?;
    let item = value.get("item").unwrap_or(&value);
    let playing_time = json_positive_i32(item, "playingtime");
    Ok(BggPlayFacts {
        min_players: json_positive_i32(item, "minplayers"),
        max_players: json_positive_i32(item, "maxplayers"),
        min_play_minutes: json_positive_i32(item, "minplaytime").or(playing_time),
        max_play_minutes: json_positive_i32(item, "maxplaytime").or(playing_time),
    })
}

pub fn parse_base_bgg_id(xml: &str, fallback_id: i32) -> Result<(i32, bool)> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|e| anyhow::anyhow!("Failed to parse BGG thing XML: {}", e))?;
    let item = doc
        .descendants()
        .find(|n| n.has_tag_name("item"))
        .ok_or_else(|| anyhow::anyhow!("BGG thing XML missing item"))?;
    let item_type = item.attribute("type").unwrap_or("boardgame");
    if item_type == "boardgameexpansion" {
        for link in item.children().filter(|n| n.has_tag_name("link")) {
            let link_type = link.attribute("type").unwrap_or("");
            let inbound = link.attribute("inbound").unwrap_or("") == "true";
            if link_type == "boardgameexpansion" && inbound {
                if let Some(id) = link.attribute("id").and_then(|s| s.parse::<i32>().ok()) {
                    return Ok((id, true));
                }
            }
        }
        return Ok((fallback_id, true));
    }
    Ok((fallback_id, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use test_log::test;

    #[test]
    fn test_bgg_service_creation() {
        let service = BGGService::new_with_url("https://boardgamegeek.com/xmlapi2".to_string());
        assert_eq!(service.api_url, "https://boardgamegeek.com/xmlapi2");
    }

    #[test]
    fn parse_expansion_inbound_base() {
        let xml = r#"
        <items>
          <item type="boardgameexpansion" id="325">
            <link type="boardgameexpansion" id="13" value="Catan" inbound="true"/>
          </item>
        </items>
        "#;
        let (base, is_exp) = parse_base_bgg_id(xml, 325).unwrap();
        assert_eq!(base, 13);
        assert!(is_exp);
    }

    #[test]
    fn parse_base_game_keeps_own_id() {
        let xml = r#"
        <items>
          <item type="boardgame" id="13">
            <link type="boardgameexpansion" id="325" value="Seafarers"/>
          </item>
        </items>
        "#;
        let (base, is_exp) = parse_base_bgg_id(xml, 13).unwrap();
        assert_eq!(base, 13);
        assert!(!is_exp);
    }

    #[test]
    fn parse_published_player_count_and_play_time() {
        let xml = r#"
        <items>
          <item type="boardgame" id="230802">
            <minplayers value="2"/>
            <maxplayers value="4"/>
            <playingtime value="45"/>
            <minplaytime value="30"/>
            <maxplaytime value="45"/>
          </item>
        </items>
        "#;
        let facts = parse_play_facts(xml).unwrap();
        assert_eq!(facts.min_players, Some(2));
        assert_eq!(facts.max_players, Some(4));
        assert_eq!(facts.min_play_minutes, Some(30));
        assert_eq!(facts.max_play_minutes, Some(45));
    }

    #[test]
    fn parse_geekdo_json_player_count_and_play_time() {
        let json = r#"{
          "item": {
            "minplayers": "2",
            "maxplayers": "4",
            "minplaytime": "30",
            "maxplaytime": "45"
          }
        }"#;
        let facts = parse_play_facts_json(json).unwrap();
        assert_eq!(facts.min_players, Some(2));
        assert_eq!(facts.max_players, Some(4));
        assert_eq!(facts.min_play_minutes, Some(30));
        assert_eq!(facts.max_play_minutes, Some(45));
    }

    #[test]
    fn parse_play_time_falls_back_to_playingtime() {
        let xml = r#"
        <items>
          <item type="boardgame" id="13">
            <minplayers value="3"/>
            <maxplayers value="4"/>
            <playingtime value="90"/>
            <minplaytime value="0"/>
            <maxplaytime value="0"/>
          </item>
        </items>
        "#;
        let facts = parse_play_facts(xml).unwrap();
        assert_eq!(facts.min_play_minutes, Some(90));
        assert_eq!(facts.max_play_minutes, Some(90));
    }

    #[test]
    fn xmlapi2_base_strips_search_urls() {
        assert_eq!(
            bgg_xmlapi2_base("https://api.geekdo.com/xmlapi2/search?type=boardgame&query="),
            "https://api.geekdo.com/xmlapi2"
        );
        assert_eq!(
            bgg_xmlapi2_base("https://boardgamegeek.com/xmlapi2"),
            "https://boardgamegeek.com/xmlapi2"
        );
        assert_eq!(
            bgg_xmlapi2_base("https://api.boardgamegeek.com/"),
            "https://boardgamegeek.com/xmlapi2"
        );
    }

    #[test]
    fn test_bgg_service_api_url_format() {
        let service = BGGService::new_with_url("https://boardgamegeek.com/xmlapi2".to_string());
        assert!(service.api_url.starts_with("https://boardgamegeek.com"));
        assert!(service.api_url.contains("xmlapi2"));
    }
}
