use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::{json, Value};

use crate::draw::Rgba;
use crate::fetch::Fetch;
use crate::inbox::Reply;
use crate::settings::{self, Choice, Field, Kind};
use crate::status::{Action, Glyph, Integration, Item, Part, Section, Status, Tile, Tone};

const INK: Rgba = Rgba(1.0, 1.0, 1.0, 0.95);
const ON_ISLAND: usize = 2;
const FLAT: f64 = 0.05;
const EVERY: Duration = Duration::from_secs(60);
const CRYPTO: &str = "Crypto";
const CURRENCIES: &str = "Currencies";
const COINS_URL: &str = "https://api.coingecko.com/api/v3/simple/price";
const PAIRS_URL: &str = "https://economia.awesomeapi.com.br/json/last/";
const DEFAULT: [&str; 2] = ["btc", "eur-brl"];

#[derive(Clone, Copy, PartialEq)]
enum Source {
    Coin(&'static str),
    Pair(&'static str, &'static str),
}

struct Asset {
    id: &'static str,
    name: &'static str,
    short: &'static str,
    source: Source,
}

const ASSETS: [Asset; 20] = [
    Asset { id: "btc", name: "Bitcoin", short: "BTC", source: Source::Coin("bitcoin") },
    Asset { id: "eth", name: "Ethereum", short: "ETH", source: Source::Coin("ethereum") },
    Asset { id: "sol", name: "Solana", short: "SOL", source: Source::Coin("solana") },
    Asset { id: "bnb", name: "BNB", short: "BNB", source: Source::Coin("binancecoin") },
    Asset { id: "xrp", name: "XRP", short: "XRP", source: Source::Coin("ripple") },
    Asset { id: "doge", name: "Dogecoin", short: "DOGE", source: Source::Coin("dogecoin") },
    Asset { id: "ada", name: "Cardano", short: "ADA", source: Source::Coin("cardano") },
    Asset { id: "avax", name: "Avalanche", short: "AVAX", source: Source::Coin("avalanche-2") },
    Asset { id: "link", name: "Chainlink", short: "LINK", source: Source::Coin("chainlink") },
    Asset { id: "sui", name: "Sui", short: "SUI", source: Source::Coin("sui") },
    Asset { id: "eur-brl", name: "Euro in reais", short: "EUR/BRL", source: Source::Pair("EUR", "BRL") },
    Asset { id: "usd-brl", name: "Dollar in reais", short: "USD/BRL", source: Source::Pair("USD", "BRL") },
    Asset { id: "gbp-brl", name: "Pound in reais", short: "GBP/BRL", source: Source::Pair("GBP", "BRL") },
    Asset { id: "eur-usd", name: "Euro in dollars", short: "EUR/USD", source: Source::Pair("EUR", "USD") },
    Asset { id: "usd-eur", name: "Dollar in euros", short: "USD/EUR", source: Source::Pair("USD", "EUR") },
    Asset { id: "gbp-usd", name: "Pound in dollars", short: "GBP/USD", source: Source::Pair("GBP", "USD") },
    Asset { id: "gbp-eur", name: "Pound in euros", short: "GBP/EUR", source: Source::Pair("GBP", "EUR") },
    Asset { id: "usd-jpy", name: "Dollar in yen", short: "USD/JPY", source: Source::Pair("USD", "JPY") },
    Asset { id: "usd-cad", name: "Dollar in CAD", short: "USD/CAD", source: Source::Pair("USD", "CAD") },
    Asset { id: "eur-jpy", name: "Euro in yen", short: "EUR/JPY", source: Source::Pair("EUR", "JPY") },
];

const MONEY: [(&str, &str); 3] = [("usd", "US dollars"), ("eur", "Euros"), ("brl", "Reais")];

#[derive(Clone, Copy, PartialEq, Debug)]
struct Quote {
    value: f64,
    change: f64,
    currency: &'static str,
}

pub struct Markets {
    watch: Vec<&'static str>,
    money: &'static str,
    quotes: HashMap<&'static str, Quote>,
    failed: bool,
}

impl Markets {
    pub fn new() -> Self {
        Self { watch: DEFAULT.to_vec(), money: "usd", quotes: HashMap::new(), failed: false }
    }

    fn watched(&self) -> impl Iterator<Item = &'static Asset> + '_ {
        self.watch.iter().filter_map(|id| ASSETS.iter().find(|asset| asset.id == *id))
    }

    fn coins_url(&self) -> Option<String> {
        let ids: Vec<&str> = self
            .watched()
            .filter_map(|asset| match asset.source {
                Source::Coin(id) => Some(id),
                Source::Pair(..) => None,
            })
            .collect();
        if ids.is_empty() {
            return None;
        }
        Some(format!("{COINS_URL}?ids={}&vs_currencies={}&include_24hr_change=true", ids.join(","), self.money))
    }

    fn pairs_url(&self) -> Option<String> {
        let pairs: Vec<String> = self
            .watched()
            .filter_map(|asset| match asset.source {
                Source::Pair(from, to) => Some(format!("{from}-{to}")),
                Source::Coin(_) => None,
            })
            .collect();
        if pairs.is_empty() {
            return None;
        }
        Some(format!("{PAIRS_URL}{}", pairs.join(",")))
    }

    fn read_coins(&mut self, body: &Value) {
        let money = self.money;
        for asset in &ASSETS {
            let Source::Coin(id) = asset.source else {
                continue;
            };
            let entry = &body[id];
            let Some(value) = entry[money].as_f64() else {
                continue;
            };
            let change = entry[format!("{money}_24h_change")].as_f64().unwrap_or(0.0);
            self.quotes.insert(asset.id, Quote { value, change, currency: currency(money) });
        }
    }

    fn read_pairs(&mut self, body: &Value) {
        for asset in &ASSETS {
            let Source::Pair(from, to) = asset.source else {
                continue;
            };
            let entry = &body[format!("{from}{to}")];
            let Some(value) = number(&entry["bid"]) else {
                continue;
            };
            let change = number(&entry["pctChange"]).unwrap_or(0.0);
            self.quotes.insert(asset.id, Quote { value, change, currency: currency(&to.to_ascii_lowercase()) });
        }
    }

    fn price(&self, asset: &Asset) -> Option<String> {
        let quote = self.quotes.get(asset.id)?;
        Some(money(quote.value, quote.currency))
    }

    fn page_status(&self, assets: &[&'static Asset]) -> Status {
        let mut parts = vec![Part::Glyph(Glyph::Chart, INK)];
        for asset in assets {
            if parts.len() > 1 {
                parts.push(Part::Divider);
            }
            parts.push(Part::Detail(asset.short.into()));
            let price = match (self.price(asset), self.quotes.get(asset.id)) {
                (Some(price), Some(quote)) => format!("{price} {}", arrow(quote.change)).trim_end().to_string(),
                _ => "\u{2026}".to_string(),
            };
            parts.push(Part::Title(price));
        }
        if parts.len() == 1 {
            parts.push(Part::Title("Pick what to watch".into()));
        }
        Status::new(Tone::Calm, parts)
    }
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(n) => n.as_f64(),
        Value::String(text) => text.parse().ok(),
        _ => None,
    }
}

fn currency(code: &str) -> &'static str {
    match code {
        "brl" => "R$",
        "eur" => "\u{20ac}",
        "gbp" => "\u{a3}",
        "jpy" => "\u{a5}",
        "cad" => "CA$",
        _ => "$",
    }
}

fn arrow(change: f64) -> &'static str {
    if change >= FLAT {
        return "\u{25b2}";
    }
    if change <= -FLAT {
        return "\u{25bc}";
    }
    ""
}

fn movement(change: f64) -> String {
    match arrow(change) {
        "" => "no change".to_string(),
        arrow => format!("{arrow} {:.1}%", change.abs()),
    }
}

pub fn money(value: f64, symbol: &str) -> String {
    let decimals = match value.abs() {
        v if v >= 1000.0 => 0,
        v if v >= 1.0 => 2,
        _ => 4,
    };
    let text = format!("{:.*}", decimals, value.abs());
    let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
    let brazilian = symbol == "R$";
    let (group, point) = if brazilian { ('.', ',') } else { (',', '.') };
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index) % 3 == 0 {
            grouped.push(group);
        }
        grouped.push(digit);
    }
    if !fraction.is_empty() {
        grouped.push(point);
        grouped.push_str(fraction);
    }
    let sign = if value < 0.0 { "-" } else { "" };
    let space = if brazilian { " " } else { "" };
    format!("{sign}{symbol}{space}{grouped}")
}

fn choices() -> Vec<Choice> {
    ASSETS
        .iter()
        .map(|asset| {
            let group = match asset.source {
                Source::Coin(_) => CRYPTO,
                Source::Pair(..) => CURRENCIES,
            };
            Choice::new(asset.id, asset.name, group)
        })
        .collect()
}

fn ids() -> Vec<&'static str> {
    ASSETS.iter().map(|asset| asset.id).collect()
}

impl Integration for Markets {
    fn id(&self) -> &str {
        "markets"
    }

    fn title(&self) -> &str {
        "Markets"
    }

    fn summary(&self) -> &str {
        "Crypto prices and exchange rates"
    }

    fn receive(&mut self, _: &str, _: &[u8], reply: Reply, _: Instant) {
        reply.send(json!({ "error": "pick what to watch with settings/markets" }).to_string());
    }

    fn items(&self, _: Instant) -> Vec<Item> {
        self.watched()
            .map(|asset| {
                let detail = match self.quotes.get(asset.id) {
                    Some(quote) => format!("{} {}", money(quote.value, quote.currency), movement(quote.change)),
                    None => "loading".to_string(),
                };
                Item {
                    key: asset.id.into(),
                    status: Status::new(Tone::Calm, vec![Part::Title(asset.name.into()), Part::Detail(detail)]),
                    busy: false,
                    source: "",
                    name: asset.name.into(),
                    activity: None,
                    ask: None,
                }
            })
            .collect()
    }

    fn sections(&self, now: Instant) -> Vec<Section> {
        let tiles: Vec<Tile> = self
            .watched()
            .map(|asset| {
                let (value, note) = match self.quotes.get(asset.id) {
                    Some(quote) => (money(quote.value, quote.currency), movement(quote.change)),
                    None if self.failed => ("\u{2026}".to_string(), "offline".to_string()),
                    None => ("\u{2026}".to_string(), "loading".to_string()),
                };
                Tile { key: asset.id.into(), label: asset.name.into(), value, note, tone: Tone::Calm, clickable: true }
            })
            .collect();
        if tiles.is_empty() {
            return vec![Section::Rows(self.items(now))];
        }
        vec![Section::Tiles(tiles)]
    }

    fn idle(&self, _: Instant) -> Status {
        if self.failed && self.quotes.is_empty() {
            return Status::new(Tone::Calm, vec![Part::Glyph(Glyph::Chart, INK), Part::Detail("prices offline".into())]);
        }
        let first: Vec<&'static Asset> = self.watched().take(ON_ISLAND).collect();
        self.page_status(&first)
    }

    fn pages(&self, now: Instant) -> Vec<Status> {
        if self.failed && self.quotes.is_empty() {
            return vec![self.idle(now)];
        }
        let all: Vec<&'static Asset> = self.watched().collect();
        if all.len() <= ON_ISLAND {
            return vec![self.page_status(&all)];
        }
        all.chunks(ON_ISLAND).map(|chunk| self.page_status(chunk)).collect()
    }

    fn open(&mut self, key: &str, _: Instant) -> Action {
        let Some(asset) = ASSETS.iter().find(|asset| asset.id == key) else {
            return Action::None;
        };
        match asset.source {
            Source::Coin(id) => Action::Open(format!("https://www.coingecko.com/en/coins/{id}")),
            Source::Pair(from, to) => Action::Open(format!("https://www.google.com/finance/quote/{from}-{to}")),
        }
    }

    fn wake(&self, _: Instant) -> Option<Duration> {
        None
    }

    fn widget(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field::new("watch", "Coins & currencies", Kind::Pick { choices: choices(), many: true })
            .with_description("The marble shows two at a time")];
        if !self.watched().any(|asset| matches!(asset.source, Source::Coin(_))) {
            return out;
        }
        let money = MONEY.iter().map(|(value, label)| Choice::new(value, label, "")).collect();
        out.push(Field::new("money", "Show crypto in", Kind::Pick { choices: money, many: false }));
        out
    }

    fn settings(&self) -> Value {
        json!({ "watch": self.watch, "money": self.money })
    }

    fn set(&mut self, key: &str, value: &Value) -> Result<(), String> {
        match key {
            "watch" => self.watch = settings::many(&ids(), value)?,
            "money" => {
                let money = settings::one(&MONEY.map(|(value, _)| value), value)?;
                if money != self.money {
                    self.quotes.retain(|id, _| ASSETS.iter().any(|a| a.id == *id && matches!(a.source, Source::Pair(..))));
                }
                self.money = money;
            }
            _ => return Err(format!("Markets has no setting \"{key}\"")),
        }
        Ok(())
    }

    fn fetches(&self) -> Vec<Fetch> {
        [self.coins_url(), self.pairs_url()].into_iter().flatten().map(|url| Fetch { url, every: EVERY }).collect()
    }

    fn fetched(&mut self, url: &str, body: Option<&str>, _: Instant) {
        let Some(body) = body else {
            self.failed = true;
            return;
        };
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            self.failed = true;
            return;
        };
        self.failed = false;
        if url.starts_with(COINS_URL) {
            self.read_coins(&value);
            return;
        }
        self.read_pairs(&value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_uses_each_currency_s_own_style() {
        assert_eq!(money(96120.4, "$"), "$96,120");
        assert_eq!(money(512400.0, "R$"), "R$ 512.400");
        assert_eq!(money(6.1234, "R$"), "R$ 6,12");
        assert_eq!(money(1.0832, "\u{20ac}"), "\u{20ac}1.08");
        assert_eq!(money(0.05123, "$"), "$0.0512");
    }

    #[test]
    fn a_move_under_a_tenth_of_a_percent_is_no_change() {
        assert_eq!(movement(0.24), "\u{25b2} 0.2%");
        assert_eq!(movement(-1.5), "\u{25bc} 1.5%");
        assert_eq!(movement(0.02), "no change");
        assert_eq!(arrow(-0.04), "");
    }

    #[test]
    fn one_call_per_source_for_everything_watched() {
        let mut markets = Markets::new();
        markets.set("watch", &json!(["btc", "eth", "eur-brl", "usd-brl"])).unwrap();
        let urls: Vec<String> = markets.fetches().into_iter().map(|f| f.url).collect();
        assert_eq!(
            urls,
            [format!("{COINS_URL}?ids=bitcoin,ethereum&vs_currencies=usd&include_24hr_change=true"), format!("{PAIRS_URL}EUR-BRL,USD-BRL"),]
        );
    }

    #[test]
    fn replies_fill_the_quotes() {
        let mut markets = Markets::new();
        let coins = format!("{COINS_URL}?ids=bitcoin");
        markets.fetched(&coins, Some(r#"{"bitcoin":{"usd":96120.7,"usd_24h_change":-1.23}}"#), Instant::now());
        markets.fetched(PAIRS_URL, Some(r#"{"EURBRL":{"bid":"6.1234","pctChange":"0.25"}}"#), Instant::now());
        let status = markets.idle(Instant::now()).conform();
        let texts: Vec<&Part> = status.parts.iter().filter(|p| matches!(p, Part::Title(_))).collect();
        assert_eq!(texts, [&Part::Title("$96,121 \u{25bc}".into()), &Part::Title("R$ 6,12 \u{25b2}".into())]);
    }

    #[test]
    fn watching_more_than_two_assets_alternates_pages() {
        let mut markets = Markets::new();
        markets.set("watch", &json!(["btc", "eth", "sol", "eur-brl"])).unwrap();
        assert_eq!(markets.pages(Instant::now()).len(), 2);
    }

    #[test]
    fn shows_crypto_currency_only_when_coins_are_watched() {
        let mut markets = Markets::new();
        let with_btc: Vec<String> = markets.fields().into_iter().map(|f| f.key).collect();
        assert_eq!(with_btc, ["watch", "money"]);
        markets.set("watch", &json!(["eur-brl", "usd-brl"])).unwrap();
        let forex_only: Vec<String> = markets.fields().into_iter().map(|f| f.key).collect();
        assert_eq!(forex_only, ["watch"]);
    }
}
