// the council is NOT impressed
use serde::Serialize;

#[derive(Clone, Serialize)]
pub struct Account {
    pub id: i32,
    pub display: String,
    pub username: String,
    pub group: String,
    pub status: String,
    pub balance: Option<u64>,
    pub days: Option<u32>,
    pub selected: bool,
}

pub fn accounts(count: usize) -> Vec<Account> {
    let seeds = [
        (
            "Kestrel",
            "kestrel_workshop",
            "Building",
            "Ready",
            Some(184),
            Some(0),
        ),
        (
            "Sora",
            "sora_builds",
            "Building",
            "Running",
            Some(0),
            Some(0),
        ),
        (
            "Quiet birch",
            "quiet_birch",
            "",
            "Not checked",
            None,
            Some(3),
        ),
        (
            "Mina's test account",
            "mina_test_04",
            "Building",
            "Sign-in required",
            None,
            Some(12),
        ),
        (
            "Night bus",
            "night_bus_7",
            "Trading",
            "Ready",
            Some(1264),
            Some(1),
        ),
        ("Ayo", "ayo_studio", "Building", "Ready", Some(43), Some(4)),
        (
            "An unusually long display name for checking the account column",
            "long_account_name_for_layout_checks",
            "",
            "Not checked",
            None,
            Some(17),
        ),
        (
            "Fern",
            "fern_archive",
            "Archive",
            "Sign-in required",
            Some(0),
            Some(46),
        ),
        (
            "Renée",
            "renee_makes",
            "Trading",
            "Ready",
            Some(508),
            Some(2),
        ),
        ("Niko", "niko_alt_2", "", "Not checked", None, None),
        (
            "Lumen",
            "lumen_afterhours",
            "Trading",
            "Ready",
            Some(19267),
            Some(6),
        ),
        ("Zee", "zee_03", "Building", "Ready", Some(7), Some(0)),
        (
            "Paper kite",
            "paper_kite",
            "Archive",
            "Not checked",
            None,
            Some(31),
        ),
        (
            "Haru",
            "haru_smallworld",
            "",
            "Sign-in required",
            None,
            Some(8),
        ),
        (
            "Theo / mobile",
            "theo_mobile",
            "",
            "Ready",
            Some(92),
            Some(5),
        ),
        (
            "April rain",
            "april_rain_86",
            "Archive",
            "Ready",
            Some(0),
            Some(61),
        ),
        (
            "Özlem",
            "ozlem_models",
            "Building",
            "Not checked",
            None,
            None,
        ),
        ("Rook", "rook_trade", "Trading", "Ready", Some(328), Some(1)),
    ];
    (0..count)
        .map(|index| {
            let (display, username, group, status, balance, days) = seeds[index % seeds.len()];
            Account {
                id: (index + 1) as i32,
                display: display.into(),
                username: if index < seeds.len() {
                    username.into()
                } else {
                    format!("{username}_{}", index + 1)
                },
                group: group.into(),
                status: status.into(),
                balance,
                days,
                selected: false,
            }
        })
        .collect()
}

pub fn argument(name: &str) -> Option<String> {
    let args: Vec<_> = std::env::args().collect();
    args.windows(2)
        .find(|pair| pair[0] == name)
        .map(|pair| pair[1].clone())
}

pub fn sample_count() -> usize {
    argument("--rows")
        .and_then(|s| s.parse().ok())
        .unwrap_or(18)
        .clamp(0, 5000)
}
