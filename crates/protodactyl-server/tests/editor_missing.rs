mod common;

use std::borrow::Cow;

use common::{body_bytes, get, router_with_assets};

const HOST: &str = "127.0.0.1:4600";

fn nothing(_: &str) -> Option<Cow<'static, [u8]>> {
    None
}

#[tokio::test]
async fn a_binary_without_the_editor_answers_with_a_plain_page_that_says_how_to_build_it() {
    let app = router_with_assets("basic", "tok", nothing);
    for path in ["/", "/compare/abc"] {
        let response = get(&app, path, HOST, Some("tok")).await;
        assert_eq!(response.status(), 200, "{path}");
        assert!(
            response.headers()["content-type"]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        let body = String::from_utf8(body_bytes(response).await).unwrap();
        assert!(body.contains("has not been built"), "{body}");
        assert!(body.contains("npm ci"), "{body}");
        assert!(body.contains("npm run build"), "{body}");
    }
    assert_eq!(
        get(&app, "/assets/app.js", HOST, Some("tok"))
            .await
            .status(),
        404
    );
}
