#[path = "../../support/mod.rs"]
mod support;

use std::{cell::RefCell, rc::Rc};

use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use moo::{
    timeline_normalization::{
        date_candidates, normalize_timeline_bars, TimelineClock, TimelineDateSelection,
        TimelineNormalizationRequest, TimelineSessionSpec,
    },
    CandleView, Market, Security,
};

struct FixedClock(DateTime<Utc>);
impl TimelineClock for FixedClock {
    fn now_utc(&self) -> DateTime<Utc> {
        self.0
    }
}

fn bar(date: NaiveDate, close: &str) -> CandleView {
    CandleView {
        is_blank: false,
        time: format!("{date} 09:30:00"),
        open: close.into(),
        high: close.into(),
        low: close.into(),
        close: close.into(),
        volume: 1,
        turnover: None,
    }
}

fn run_harness(
    selection: TimelineDateSelection,
    clock: &impl TimelineClock,
    responses: Vec<Vec<CandleView>>,
) -> (Vec<NaiveDate>, Option<NaiveDate>, usize) {
    let security = Security::new(Market::Us, "AAPL");
    let candidates = date_candidates(selection, clock).candidates;
    let attempted = Rc::new(RefCell::new(Vec::new()));
    let mut responses = responses.into_iter();
    let mut selected = None;
    let mut count = 0;
    for date in candidates {
        attempted.borrow_mut().push(date);
        count += 1;
        let bars = responses.next().unwrap_or_default();
        if bars.is_empty() {
            if matches!(selection, TimelineDateSelection::Explicit(_)) {
                break;
            }
            continue;
        }
        let result = normalize_timeline_bars(&TimelineNormalizationRequest {
            symbol: &security,
            selected_date: date,
            session: TimelineSessionSpec::us_rth(),
            bars: &bars,
        });
        if result.is_ok() {
            selected = Some(date);
            break;
        }
        if matches!(selection, TimelineDateSelection::Explicit(_)) {
            break;
        }
    }
    (attempted.take(), selected, count)
}

#[test]
fn latest_empty_then_success_requests_exact_candidates() {
    let clock = FixedClock(Utc.with_ymd_and_hms(2026, 7, 28, 12, 0, 0).unwrap());
    let first = date_candidates(TimelineDateSelection::Latest, &clock).candidates[0];
    let second = date_candidates(TimelineDateSelection::Latest, &clock).candidates[1];
    let (attempted, selected, count) = run_harness(
        TimelineDateSelection::Latest,
        &clock,
        vec![vec![], vec![bar(second, "100")]],
    );
    assert_eq!(attempted, vec![first, second]);
    assert_eq!(selected, Some(second));
    assert_eq!(count, 2);
}

#[test]
fn explicit_empty_is_one_shot() {
    let date = NaiveDate::from_ymd_opt(2026, 7, 28).unwrap();
    let clock = FixedClock(Utc::now());
    let (attempted, selected, count) =
        run_harness(TimelineDateSelection::Explicit(date), &clock, vec![vec![]]);
    assert_eq!(attempted, vec![date]);
    assert_eq!(selected, None);
    assert_eq!(count, 1);
}
