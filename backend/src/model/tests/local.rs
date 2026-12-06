use super::*;
use futures_util::stream;
use serde_json::{Value, json};
use std::convert::Infallible;

const IDLE: Duration = Duration::from_secs(900);

/// Exercise the same SSE parser used on the loopback socket. Tokio's virtual clock lets a
/// recording request take longer than fifteen minutes without sleeping in the test suite.
async fn run(events: Vec<(u64, String)>) -> Result<Completion<Value>> {
    let stream = stream::iter(events).then(|(delay, data)| async move {
        tokio::time::sleep(Duration::from_secs(delay)).await;
        Ok::<_, Infallible>(data.into_bytes())
    });
    read_completion(stream.eventsource(), Progress::new(), IDLE).await
}

fn data(chunk: Value) -> String {
    format!("data: {chunk}\n\n")
}

fn choice(delta: Value, finish: Option<&str>) -> String {
    data(json!({"choices":[{"index":0,"delta":delta,"finish_reason":finish}]}))
}

#[tokio::test(start_paused = true)]
async fn active_prompt_reasoning_and_answer_can_exceed_the_saved_deadline() {
    let counts = json!({"prompt_tokens":500,"completion_tokens":42,"total_tokens":542,
        "completion_tokens_details":{"reasoning_tokens":40}});
    let result = run(vec![
        (
            800,
            data(json!({"choices":[],"prompt_progress":{"processed":200}})),
        ),
        (
            800,
            data(json!({"choices":[],"prompt_progress":{"processed":500}})),
        ),
        (
            800,
            choice(json!({"reasoning_content":"private rationale"}), None),
        ),
        (800, choice(json!({"content":"{\"ok\":"}), None)),
        (800, choice(json!({"content":"true}"}), None)),
        (0, choice(json!({}), Some("stop"))),
        (0, data(json!({"choices":[],"usage":counts}))),
        (0, "data: [DONE]\n\n".into()),
    ])
    .await
    .unwrap();
    assert_eq!(result.value, json!({"ok":true}));
    assert!(result.elapsed_ms >= 4_000_000);
    let usage = result.usage.unwrap();
    assert_eq!(
        (
            usage.input_tokens,
            usage.output_tokens,
            usage.reasoning_tokens
        ),
        (500, 42, 40)
    );
}

#[tokio::test(start_paused = true)]
async fn heartbeats_and_repeated_counters_do_not_hide_a_stall() {
    let snapshot = data(
        json!({"choices":[{"index":0,"delta":{"role":"assistant","content":null}}],
        "timings":{"predicted_n":13},"prompt_progress":{"processed":500}}),
    );
    let error = run(vec![
        (60, snapshot.clone()),
        (400, ": ping\n\n".into()),
        (400, snapshot),
        (400, choice(json!({"content":"too late"}), None)),
    ])
    .await
    .unwrap_err();
    assert!(matches!(
        error,
        Error::Stalled {
            stage: "generating output",
            prompt_tokens: Some(500),
            generated_tokens: Some(13),
            last_progress_secs: 60,
            idle_secs: 900
        }
    ));
}

#[tokio::test(start_paused = true)]
async fn only_a_finished_stream_can_return_its_answer_with_or_without_usage() {
    let answer = choice(json!({"content":"true"}), None);
    enum Expected {
        Answer,
        Limit,
        Incomplete,
    }
    for (reason, done, expected) in [
        (Some("stop"), true, Expected::Answer),
        (Some("length"), true, Expected::Limit),
        (None, true, Expected::Incomplete),
        (Some("stop"), false, Expected::Incomplete),
    ] {
        let mut events = vec![
            (0, data(json!({"choices":[],"prompt_progress":{}}))),
            (0, answer.clone()),
            (
                0,
                data(json!({"choices":[],"usage":{"completion_tokens":1}})),
            ),
        ];
        if reason.is_some() {
            events.push((0, choice(json!({}), reason)));
        }
        if done {
            events.push((0, "data: [DONE]\n\n".into()));
        }
        let result = run(events).await;
        match expected {
            Expected::Answer => {
                let completion = result.unwrap();
                assert_eq!(completion.value, json!(true));
                assert_eq!(completion.usage, None);
            }
            Expected::Limit => assert!(matches!(result, Err(Error::OutputLimitReached))),
            Expected::Incomplete => assert!(matches!(result, Err(Error::IncompleteResponse))),
        }
    }
}
