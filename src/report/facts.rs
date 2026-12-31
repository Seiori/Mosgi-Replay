use super::{Report, Watch};
use crate::{
    library::{Details, Moment},
    live::{Kind, STREAKS},
    player::gold,
    recordings::counted,
    stats::{Line, Played},
    symbols::{CROWN, FLAG, HELP, SKULL, STAR, SWORDS, Symbol, TOWER},
    ui::{BAD, GOOD, TEXT, clock},
};

const CLEAR_LEAD: f64 = 1000.;
const FEW: usize = 3;
const CROWD: usize = 2;
const SOON: f64 = 60.;
const FEW_WARDS: u32 = 5;
const BARON_LASTS: f64 = 180.;

pub struct Fact {
    pub tags: Vec<&'static str>,
    pub times: usize,
    pub picture: Symbol,
    pub good: bool,
    pub text: String,
    pub watch: Option<Watch>,
}

impl Fact {
    pub fn ink(&self) -> u32 {
        match (self.picture, self.good) {
            (STAR, _) => TEXT,
            (_, true) => GOOD,
            (_, false) => BAD,
        }
    }
}

type Number = fn(&Line) -> u32;

const BEST: [(&str, &str, Number); 5] = [
    ("Top damage", "damage", |line| line.damage),
    ("Top kills", "kills", |line| line.kills as u32),
    ("Top CS", "CS", |line| line.minions),
    ("Top gold", "gold", |line| line.gold),
    ("Top vision", "vision", |line| line.vision),
];

pub fn tagged(details: &Details, played: Option<&Played>) -> Vec<Fact> {
    let streaks: Vec<&Moment> = details
        .events
        .iter()
        .filter(|event| event.streak().is_some())
        .collect();
    let finished = streaks.iter().enumerate().filter(|(index, event)| {
        let next = streaks.get(index + 1).and_then(|next| next.streak());
        next.is_none() || next != event.streak().map(|kills| kills + 1)
    });
    let finished: Vec<&Moment> = finished.map(|(_, event)| *event).collect();
    let marks = details
        .events
        .iter()
        .filter(|event| event.kind == Kind::Mark);
    let streaks = STREAKS.into_iter().rev().map(|name| {
        let streaks = finished.iter().filter(|event| event.label == name);
        (name, name, STAR, streaks.copied().collect::<Vec<_>>())
    });
    let mut facts: Vec<Fact> = streaks
        .chain([("Marked", "Marked moment", FLAG, marks.collect())])
        .filter(|(.., moments)| !moments.is_empty())
        .map(|(tag, one, picture, moments)| Fact {
            tags: vec![tag],
            times: moments.len(),
            picture,
            good: true,
            text: counted(moments.len(), one),
            watch: Some(match moments[..] {
                [moment] => Watch::Fight(moment.game_seconds),
                _ => Watch::Reel(moments.iter().map(|moment| moment.game_seconds).collect()),
            }),
        })
        .collect();
    facts.extend(
        played
            .into_iter()
            .flat_map(|played| facts_of(details, played)),
    );
    facts.retain(|fact| !fact.tags.is_empty());
    facts
}

pub fn facts_of(details: &Details, played: &Played) -> Vec<Fact> {
    let mut facts = Vec::new();
    facts.extend(best(&played.players));
    facts.extend(swing(details, played));
    facts.extend(turning_point(details, played));
    facts.extend(about_deaths(details, played));
    facts.extend(played.first_blood.map(|seconds| Fact {
        tags: vec!["First blood"],
        times: 1,
        picture: SWORDS,
        good: true,
        text: "You got first blood".into(),
        watch: Some(Watch::Fight(seconds)),
    }));
    facts
}

fn lead_at(details: &Details, played: &Played, seconds: f64) -> f64 {
    gold::at(&played.gold, details.video_time(seconds)).unwrap_or(0.)
}

impl Report {
    pub fn lead_at(&self, played: &Played, seconds: f64) -> f64 {
        lead_at(&self.details, played, seconds)
    }
}

fn swing(details: &Details, played: &Played) -> Option<Fact> {
    let sign = if played.result == "Win" { -1. } else { 1. };
    let furthest = |sign: f64| {
        played
            .gold
            .iter()
            .copied()
            .max_by(|(_, a), (_, b)| (a * sign).total_cmp(&(b * sign)))
    };
    let clear = |(_, lead): &(f64, f64)| lead.abs() >= CLEAR_LEAD;
    let (video, lead) = furthest(sign)
        .filter(|(video, lead)| lead * sign > 0. && clear(&(*video, *lead)))
        .or_else(|| furthest(-sign).filter(clear))?;
    let seconds = details.game_time(video);
    let side = if lead > 0. { "ahead" } else { "behind" };
    let won = played.result == "Win";
    let tag = match lead > 0. {
        true if played.result == "Lose" => vec!["Lost lead"],
        false if won => vec!["Comeback"],
        _ => Vec::new(),
    };
    Some(Fact {
        tags: tag,
        times: 1,
        picture: FLAG,
        good: won,
        text: format!(
            "Your team was {} gold {side} at {}",
            commas(lead.abs()),
            clock(seconds as u64)
        ),
        watch: Some(Watch::Fight(seconds)),
    })
}

fn turning_point(details: &Details, played: &Played) -> Option<Fact> {
    let won = match played.result {
        "Win" => true,
        "Lose" => false,
        _ => return None,
    };
    let wanted = |lead: f64| if won { lead > 0. } else { lead < 0. };
    let after = played.gold.iter().rposition(|(_, lead)| !wanted(*lead))?;
    let (from, before) = played.gold[after];
    let (to, then) = *played.gold.get(after + 1)?;
    if before == 0. {
        return None;
    }
    let video = from + (to - from) * before / (before - then);
    let seconds = details.game_time(video);
    let when = clock(seconds as u64);
    let baron = played
        .barons
        .iter()
        .rfind(|(taken, mine)| *mine == won && (0. ..=BARON_LASTS).contains(&(seconds - taken)));
    let text = match (won, baron) {
        (false, Some((taken, _))) => format!(
            "They took Baron at {}, and your lead was gone by {when}",
            clock(*taken as u64)
        ),
        (true, Some((taken, _))) => format!(
            "Your team took Baron at {}, and the lead for good at {when}",
            clock(*taken as u64)
        ),
        (false, None) => format!("Your team lost the lead for good at {when}"),
        (true, None) => format!("Your team took the lead for good at {when}"),
    };
    let start = baron.map_or(seconds, |(taken, _)| *taken);
    Some(Fact {
        tags: baron.map(|_| "Baron swing").into_iter().collect(),
        times: 1,
        picture: if baron.is_some() { CROWN } else { FLAG },
        good: won,
        text,
        watch: Some(Watch::Fight(start)),
    })
}

fn about_deaths(details: &Details, played: &Played) -> Vec<Fact> {
    let all = played.deaths.len();
    let count = |some: usize| {
        if some == all {
            format!("All {all} of your deaths")
        } else {
            format!("{some} of your {all} deaths")
        }
    };
    let taken_after = |death: f64| {
        let mut taken = played.taken.iter();
        taken.any(|(seconds, mine)| !mine && (0. ..=SOON).contains(&(seconds - death)))
    };
    let pick = |wanted: &dyn Fn(f64, usize) -> bool| -> Vec<f64> {
        let deaths = played.deaths.iter();
        deaths
            .filter(|death| wanted(death.seconds, death.helpers))
            .map(|death| death.seconds)
            .collect()
    };
    let ahead = pick(&|seconds, _| lead_at(details, played, seconds) > 0.);
    let crowded = pick(&|_, helpers| helpers >= CROWD);
    let costly = pick(&|seconds, _| taken_after(seconds));
    let mut facts = Vec::new();
    if ahead.len() >= FEW && ahead.len() * 2 >= all {
        facts.push((
            "Died while ahead",
            SKULL,
            format!("{} came while your team was ahead", count(ahead.len())),
            ahead,
        ));
    }
    if crowded.len() >= FEW && crowded.len() * 2 >= all {
        facts.push((
            "Outnumbered",
            HELP,
            format!("{} were to three or more enemies", count(crowded.len())),
            crowded,
        ));
    }
    if costly.len() >= FEW {
        facts.push((
            "Costly deaths",
            TOWER,
            format!(
                "After {}, they took an objective within a minute",
                count(costly.len()).replacen("All", "all", 1)
            ),
            costly,
        ));
    }
    facts
        .into_iter()
        .map(|(tag, picture, text, deaths)| Fact {
            tags: vec![tag],
            times: 1,
            picture,
            good: false,
            text,
            watch: Some(Watch::Reel(deaths)),
        })
        .collect()
}

fn best(players: &[Line]) -> Option<Fact> {
    let me = players.iter().find(|line| line.me)?;
    let seen = has_vision(players);
    let most = |among: &dyn Fn(&Line) -> bool| -> Vec<(&'static str, &'static str)> {
        BEST.into_iter()
            .filter(|(_, name, _)| seen || *name != "vision")
            .filter(|(.., number)| {
                let mut others = players.iter().filter(|line| !line.me && among(line));
                others.all(|line| number(line) < number(me))
            })
            .map(|(tag, name, _)| (tag, name))
            .collect()
    };
    let everyone = most(&|_| true);
    let (best, among) = if everyone.is_empty() {
        (most(&|line| line.mine), "on your team")
    } else {
        (everyone, "in the game")
    };
    let (tags, names): (Vec<_>, Vec<_>) = best.into_iter().unzip();
    let (last, rest) = names.split_last()?;
    let names = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    Some(Fact {
        tags,
        times: 1,
        picture: CROWN,
        good: true,
        text: format!("You had the most {names} {among}"),
        watch: None,
    })
}

pub fn has_vision(players: &[Line]) -> bool {
    players.iter().any(|player| player.vision >= FEW_WARDS)
}

pub fn commas(number: f64) -> String {
    let digits = format!("{number:.0}");
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
