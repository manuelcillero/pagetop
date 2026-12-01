use pagetop::prelude::*;

use action::record::{ExtendRecord, RecordParts};

// Actions are registered once per process: every contribution of this test is declared by a single
// extension and the cases are different tests on top of it.

struct ComputerRecord {
    id: i32,
}

struct PrinterRecord;

fn text(value: String) -> Html {
    Html::with(move |_| html! { (value) })
}

fn heavy(parts: &mut RecordParts, record: &ComputerRecord) {
    parts.add_content(text(format!("heavy-{}", record.id)));
}

fn tied(parts: &mut RecordParts, record: &ComputerRecord) {
    parts.add_content(text(format!("tied-{}", record.id)));
}

fn light(parts: &mut RecordParts, record: &ComputerRecord) {
    parts.add_content(text(format!("light-{}", record.id)));
    parts.add_action(text(format!("button-{}", record.id)));
}

fn printer(parts: &mut RecordParts, _: &PrinterRecord) {
    parts.add_content(text("printer".to_string()));
}

struct Ext;

#[async_trait]
impl Extension for Ext {
    fn actions(&self) -> Vec<ActionBox> {
        actions![
            ExtendRecord::<ComputerRecord>::new(heavy).with_weight(10),
            ExtendRecord::<ComputerRecord>::new(tied).with_weight(10),
            ExtendRecord::<ComputerRecord>::new(light).with_weight(-5),
            ExtendRecord::<PrinterRecord>::new(printer),
        ]
    }
}

async fn render(children: Vec<Child>) -> String {
    let mut cx = Context::new(web::test::TestRequest::get().to_http_request());
    let mut html = String::new();
    for child in children {
        html.push_str(&child.render(&mut cx).await.into_string());
    }
    html
}

#[pagetop::test]
async fn contributions_are_collected_by_weight_then_registration_with_the_record() {
    let _ = Application::prepare(&Ext).await;
    let (content, actions) = RecordParts::collect(&ComputerRecord { id: 7 }).into_parts();
    assert_eq!(render(content).await, "light-7heavy-7tied-7");
    assert_eq!(render(actions).await, "button-7");
}

#[pagetop::test]
async fn each_record_type_gets_only_its_own_contributions() {
    let _ = Application::prepare(&Ext).await;
    let (content, actions) = RecordParts::collect(&PrinterRecord).into_parts();
    assert_eq!(render(content).await, "printer");
    assert!(actions.is_empty());
}

#[pagetop::test]
async fn a_record_without_contributions_gets_nothing() {
    struct Unextended;

    let _ = Application::prepare(&Ext).await;
    let (content, actions) = RecordParts::collect(&Unextended).into_parts();
    assert!(content.is_empty());
    assert!(actions.is_empty());
}
