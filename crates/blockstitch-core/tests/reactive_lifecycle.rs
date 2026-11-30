use blockstitch_core::execution::Deadline;

// Points describe order within one replay, not durations or physical timestamps.
type Point = u8;
type Step = (Point, Event);

#[derive(Clone, Copy)]
enum Event {
    Cue {
        fresh_until: Point,
        response_until: Point,
    },
    ResponseAuthorized,
    NeutralAcknowledged,
    ResumeAuthorized {
        sampled_at: Point,
    },
    EndGoal,
}

use Event::*;

#[derive(Debug, PartialEq, Eq)]
enum Violation {
    UnorderedTrace,
    SecondCue,
    UnauthorizedResponse,
    InvalidResume,
    IncompleteTrace,
}

fn check_trace(trace: &[Step]) -> Result<(), (Point, Violation)> {
    let mut last = 0;
    let mut response_deadline = None;
    let mut response_authorized = false;
    let mut neutral_at = None;
    let mut ended = false;
    for &(point, event) in trace {
        if point <= last {
            return Err((point, Violation::UnorderedTrace));
        }
        last = point;
        match event {
            Cue {
                fresh_until,
                response_until,
            } => {
                if ended || response_deadline.is_some() {
                    return Err((point, Violation::SecondCue));
                }
                response_deadline =
                    Some(Deadline::at(fresh_until).within(Deadline::at(response_until)));
            }
            ResponseAuthorized => {
                let eligible =
                    response_deadline.is_some_and(|deadline| deadline.check(point, ended).is_ok());
                if !eligible || neutral_at.is_some() {
                    return Err((point, Violation::UnauthorizedResponse));
                }
                response_authorized = true;
            }
            NeutralAcknowledged => {
                neutral_at.get_or_insert(point);
            }
            ResumeAuthorized { sampled_at } => {
                let reacquired = neutral_at.is_some_and(|neutral| neutral < sampled_at);
                if ended || !response_authorized || !reacquired || sampled_at >= point {
                    return Err((point, Violation::InvalidResume));
                }
            }
            EndGoal => ended = true,
        }
    }
    if !ended || neutral_at.is_none() {
        return Err((last, Violation::IncompleteTrace));
    }
    Ok(())
}

const FRESH_CUE: Event = Cue {
    fresh_until: 7,
    response_until: 4,
};

const RESUMED: &[Step] = &[
    (1, FRESH_CUE),
    (2, ResponseAuthorized),
    (5, NeutralAcknowledged),
    (7, ResumeAuthorized { sampled_at: 6 }),
    (8, EndGoal),
];

const LATE_CUE: &[Step] = &[
    (
        3,
        Cue {
            fresh_until: 2,
            response_until: 6,
        },
    ),
    (5, NeutralAcknowledged),
    (6, EndGoal),
];

const CANCELLED: &[Step] = &[
    (1, FRESH_CUE),
    (2, ResponseAuthorized),
    (3, EndGoal),
    (5, NeutralAcknowledged),
];

const GOAL_LOST: &[Step] = &[
    (1, FRESH_CUE),
    (2, ResponseAuthorized),
    (5, NeutralAcknowledged),
    (8, EndGoal),
];

#[test]
fn admits_a_fresh_response_then_resumes_with_post_cleanup_evidence() {
    assert_eq!(check_trace(RESUMED), Ok(()));
}

#[test]
fn expired_cue_can_only_end_without_a_response() {
    assert_eq!(check_trace(LATE_CUE), Ok(()));
    let mut trace = LATE_CUE.to_vec();
    trace.insert(1, (4, ResponseAuthorized));
    assert_eq!(
        check_trace(&trace),
        Err((4, Violation::UnauthorizedResponse))
    );
}

#[test]
fn an_admitted_cue_can_expire_before_effect_authorization() {
    for (fresh_until, response_until) in [(4, 7), (7, 4)] {
        let cue = Cue {
            fresh_until,
            response_until,
        };
        let trace = [(1, cue), (4, ResponseAuthorized)];
        assert_eq!(
            check_trace(&trace),
            Err((4, Violation::UnauthorizedResponse))
        );
        let trace = [(1, cue), (3, ResponseAuthorized), (4, ResponseAuthorized)];
        assert_eq!(
            check_trace(&trace),
            Err((4, Violation::UnauthorizedResponse))
        );
    }
}

#[test]
fn cancellation_closes_authorization_but_allows_cleanup() {
    assert_eq!(check_trace(CANCELLED), Ok(()));
    let trace = [
        (
            1,
            Cue {
                fresh_until: 8,
                response_until: 8,
            },
        ),
        (2, ResponseAuthorized),
        (3, EndGoal),
        (4, ResponseAuthorized),
    ];
    assert_eq!(
        check_trace(&trace),
        Err((4, Violation::UnauthorizedResponse))
    );

    assert_eq!(
        check_trace(&CANCELLED[..3]),
        Err((3, Violation::IncompleteTrace))
    );

    let mut trace = CANCELLED.to_vec();
    trace.push((7, ResumeAuthorized { sampled_at: 6 }));
    assert_eq!(check_trace(&trace), Err((7, Violation::InvalidResume)));
}

#[test]
fn resuming_requires_cleanup_and_new_evidence() {
    assert_eq!(check_trace(GOAL_LOST), Ok(()));
    let trace = [
        (1, FRESH_CUE),
        (2, ResponseAuthorized),
        (7, ResumeAuthorized { sampled_at: 6 }),
    ];
    assert_eq!(check_trace(&trace), Err((7, Violation::InvalidResume)));

    for sampled_at in [4, 5] {
        let trace = [
            (1, FRESH_CUE),
            (2, ResponseAuthorized),
            (5, NeutralAcknowledged),
            (7, ResumeAuthorized { sampled_at }),
        ];
        assert_eq!(check_trace(&trace), Err((7, Violation::InvalidResume)));
    }
}

#[test]
fn a_second_cue_is_outside_the_single_interrupt_contract() {
    let trace = [(1, FRESH_CUE), (2, FRESH_CUE)];
    assert_eq!(check_trace(&trace), Err((2, Violation::SecondCue)));
}
