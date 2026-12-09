//! Routes drawn inside a loop over a literal Array (rubys/roundhouse#999).
//!
//! `%w[alpha beta].each { |page| get page, to: "pages##{page}" }` is a
//! call with a receiver, and the walker skipped every receiver-bearing
//! call (the guard is there for a nested `routes.draw`), block and all,
//! with no gap. Rails evaluates `routes.rb` as Ruby and draws one route
//! per element. A literal Array of Strings or Symbols is now unrolled,
//! the block parameter bound in the route evaluator's frame; any other
//! receiver-bearing call with a block is a located `Unsupported` gap.
//!
//! The expected answers are Rails 8.1.4's on the same app, booted
//! in-process with `Rack::MockRequest`.
//!
//! A Hash literal loop in the one shape a large Rails app writes is
//! written out by hand, one route call per pair, each block variable
//! replaced by the pair's literal
//! (`{ open: "open_order" }.each do |path, action| post path, to: "orders##{action}" end`).
//! A Hash loop of any other body is walked once per pair with its block parameters bound, as an Array loop is,
//! when each parameter is read only as its text: the whole of a `#{…}` in a String, or the whole value of `as:`
//! (`{ "/history" => %i[history memory_history] }.each do |suffix, (action, name)| get "memory#{suffix}", … end`).
//! Any other Hash loop stays the located gap it is on main.

#[path = "support/prerequisite.rs"]
mod prerequisite;
#[path = "support/scratch.rs"]
mod scratch;
use roundhouse::det::HashMap;

use roundhouse::ingest::routes::ingest_routes_with_draws;
use roundhouse::ingest::{survey, IngestError};
use roundhouse::lower::flatten_routes;
use roundhouse::project::BuildTarget;
use roundhouse::App;

#[path = "support/emit_and_run.rs"]
mod emit_and_run;

fn ingest(source: &str) -> Result<roundhouse::dialect::RouteTable, IngestError> {
    let (result, _) = roundhouse::ingest::prism::scope(|| {
        ingest_routes_with_draws(source.as_bytes(), "config/routes.rb", &HashMap::default())
    });
    result
}

/// `VERB /path controller#action` for every flattened route, in order.
fn routes_of(source: &str) -> Vec<String> {
    let mut app = App::default();
    app.routes = ingest(source).expect("strict ingest accepts the loop");
    flatten_routes(&app)
        .into_iter()
        .map(|r| format!("{:?} {} {}#{}", r.method, r.path, r.controller.0, r.action))
        .collect()
}

fn survey_ingest(source: &str) -> (Vec<String>, Vec<String>) {
    survey::activate();
    let result = ingest(source);
    let gaps = survey::drain();
    let mut app = App::default();
    app.routes = result.expect("survey mode recovers the sibling routes");
    let paths = flatten_routes(&app).into_iter().map(|r| r.path).collect();
    (paths, gaps.iter().map(|g| g.to_string()).collect())
}

fn draw(body: &str) -> String {
    format!("Rails.application.routes.draw do\n{body}end\n")
}

#[test]
fn a_percent_w_loop_draws_one_route_per_element() {
    let routes = routes_of(&draw("  %w[alpha beta].each { |page| get page, to: \"pages##{page}\" }\n"));
    assert_eq!(
        routes,
        vec!["Get /alpha PagesController#alpha", "Get /beta PagesController#beta"],
    );
}

#[test]
fn an_interpolated_path_reads_the_loop_variable() {
    let routes =
        routes_of(&draw("  %w[alpha beta].each do |page|\n    get \"docs/#{page}\", to: \"pages##{page}\"\n  end\n"));
    assert_eq!(
        routes,
        vec!["Get /docs/alpha PagesController#alpha", "Get /docs/beta PagesController#beta"],
    );
}

#[test]
fn symbol_arrays_draw_resources_with_their_options() {
    let percent_i = routes_of(&draw("  %i[widgets gadgets].each { |name| resources name, only: :index }\n"));
    let brackets =
        routes_of(&draw("  [:widgets, :gadgets].each do |name|\n    resources name, only: :index\n  end\n"));
    let expected = vec!["Get /widgets WidgetsController#index", "Get /gadgets GadgetsController#index"];
    assert_eq!(percent_i, expected);
    assert_eq!(brackets, expected);

    let with_path = routes_of(&draw("  %i[widgets].each { |n| resources n, only: [:show], path: \"w\" }\n"));
    assert_eq!(with_path, vec!["Get /w/:id WidgetsController#show"]);
}

#[test]
fn a_loop_inside_a_namespace_keeps_the_namespace() {
    let routes = routes_of(&draw(
        "  namespace :admin do\n    %w[alpha beta].each { |page| get page, to: \"pages##{page}\" }\n  end\n",
    ));
    assert_eq!(
        routes,
        vec![
            "Get /admin/alpha Admin::PagesController#alpha",
            "Get /admin/beta Admin::PagesController#beta",
        ],
    );
}

/// The loop's frame copies the concern's, so `options` is still bound
/// inside the block.
#[test]
fn a_loop_inside_a_concern_still_sees_the_concern_options() {
    let routes = routes_of(&draw(
        "  concern :paged do |options|\n    %w[alpha beta].each { |page| get \"#{options[:prefix]}#{page}\", to: \"pages##{page}\" }\n  end\n  concerns :paged, prefix: \"p_\"\n",
    ));
    assert_eq!(
        routes,
        vec!["Get /p_alpha PagesController#alpha", "Get /p_beta PagesController#beta"],
    );
}

/// `each_with_index` binds its second parameter to the element's index, which the body may read.
#[test]
fn each_with_index_binds_the_index() {
    let routes = routes_of(&draw("  %w[alpha beta].each_with_index { |page, i| get \"#{page}#{i}\", to: \"pages##{page}\" }\n"));
    assert_eq!(routes, vec!["Get /alpha0 PagesController#alpha", "Get /beta1 PagesController#beta"]);
}

/// A collection the walker cannot read (a constant, a computed value) or
/// a block method other than `each` or `each_with_index` is a gap with a line, not a silent
/// skip. Strict ingest fails; survey keeps the sibling routes.
#[test]
fn any_other_receiver_block_is_a_located_gap() {
    for (body, line) in [
        ("  PAGES.each { |page| get page, to: \"pages##{page}\" }\n", 3),
        ("  2.times { |i| get \"p#{i}\", to: \"pages#show\" }\n", 3),
        ("  [page_name].each { |page| get page, to: \"pages##{page}\" }\n", 3),
    ] {
        let source = draw(&format!("  get \"plain\", to: \"pages#plain\"\n{body}"));
        assert!(ingest(&source).is_err(), "strict ingest fails loud: {source}");
        let (paths, gaps) = survey_ingest(&source);
        assert_eq!(paths, vec!["/plain"], "the sibling route survives: {source}");
        assert!(
            gaps.iter().any(|m| m.contains("unsupported routes DSL") && m.contains(&format!("line {line}"))),
            "the loop is ledgered with its line: {gaps:?}"
        );
    }
}

/// `VERB /path controller#action name` for every flattened route, in order; `-` for a route without a helper.
fn table_of(source: &str) -> Vec<String> {
    let mut app = App::default();
    app.routes = ingest(source).expect("strict ingest accepts the loop");
    flatten_routes(&app)
        .into_iter()
        .map(|r| {
            let name = if r.named { r.as_name.as_str() } else { "-" };
            format!("{} {} {}#{} {name}", format!("{:?}", r.method).to_uppercase(), r.path, r.controller.0, r.action)
        })
        .collect()
}

/// Hash loops of the shapes a large Rails app draws: Symbol keys read into a path, and a mix of
/// Symbol and String keys given as the path itself, inside a scope a word-list loop draws twice.
const HASH_LOOPS: &str = r#"Rails.application.routes.draw do
  get "/posts/:id", to: "posts#show", as: :post
  { publish: "publish", archive: "archive_now" }.each do |path, action|
    post "/posts/:id/#{path}", to: "posts##{action}"
  end
  %w[north south].each do |region|
    scope "shops/#{region}/:shop_id" do
      { open: "open_order", pack: "pack" }.each do |path, action|
        post "orders/:order_id/#{path}", to: "shop_orders##{action}"
      end
      { exports: "request_export", "exports/status" => "export_status", restock: "restock_all" }.each do |path, action|
        post path, to: "shop_orders##{action}"
      end
    end
  end
end
"#;

/// `HASH_LOOPS` written out by hand: what Rails draws for it, statement for statement.
const HASH_LOOPS_UNROLLED: &str = r#"Rails.application.routes.draw do
  get "/posts/:id", to: "posts#show", as: :post
  post "/posts/:id/publish", to: "posts#publish"
  post "/posts/:id/archive", to: "posts#archive_now"
  scope "shops/north/:shop_id" do
    post "orders/:order_id/open", to: "shop_orders#open_order"
    post "orders/:order_id/pack", to: "shop_orders#pack"
    post :exports, to: "shop_orders#request_export"
    post "exports/status", to: "shop_orders#export_status"
    post :restock, to: "shop_orders#restock_all"
  end
  scope "shops/south/:shop_id" do
    post "orders/:order_id/open", to: "shop_orders#open_order"
    post "orders/:order_id/pack", to: "shop_orders#pack"
    post :exports, to: "shop_orders#request_export"
    post "exports/status", to: "shop_orders#export_status"
    post :restock, to: "shop_orders#restock_all"
  end
end
"#;

/// Rails 8.1.4's `bin/rails routes` for `HASH_LOOPS` and for `HASH_LOOPS_UNROLLED`, in its order: verb, path,
/// controller#action and route name (`-` for none). `rails_draws_the_hash_loops_as_listed` checks it against Rails.
const HASH_LOOPS_RAILS: &str = "\
GET /posts/:id(.:format) posts#show post
POST /posts/:id/publish(.:format) posts#publish -
POST /posts/:id/archive(.:format) posts#archive_now -
POST /shops/north/:shop_id/orders/:order_id/open(.:format) shop_orders#open_order -
POST /shops/north/:shop_id/orders/:order_id/pack(.:format) shop_orders#pack -
POST /shops/north/:shop_id/exports(.:format) shop_orders#request_export exports
POST /shops/north/:shop_id/exports/status(.:format) shop_orders#export_status exports_status
POST /shops/north/:shop_id/restock(.:format) shop_orders#restock_all restock
POST /shops/south/:shop_id/orders/:order_id/open(.:format) shop_orders#open_order -
POST /shops/south/:shop_id/orders/:order_id/pack(.:format) shop_orders#pack -
POST /shops/south/:shop_id/exports(.:format) shop_orders#request_export -
POST /shops/south/:shop_id/exports/status(.:format) shop_orders#export_status -
POST /shops/south/:shop_id/restock(.:format) shop_orders#restock_all -
";

/// A literal Hash loop draws one route call per pair, in the Hash's order, each block variable replaced by the pair's
/// literal: the same table its unrolled statements draw, which is Rails'.
#[test]
fn a_literal_hash_loop_draws_one_route_per_pair() {
    let looped = table_of(HASH_LOOPS);
    assert_eq!(looped, table_of(HASH_LOOPS_UNROLLED));
    let rails: Vec<String> = HASH_LOOPS_RAILS
        .lines()
        .map(|line| {
            let [verb, path, to, name] = line.split(' ').collect::<Vec<_>>()[..] else { panic!("{line}") };
            let (controller, action) = to.split_once('#').unwrap();
            let class: String = controller.split('_').map(|w| w[..1].to_uppercase() + &w[1..]).collect();
            format!("{verb} {} {class}Controller#{action} {name}", path.trim_end_matches("(.:format)"))
        })
        .collect();
    assert_eq!(looped, rails);
}

/// A Symbol key given as the whole path is a Symbol path, as `post :exports` is: the route sits at `/exports`, not at
/// its scope's own path. Each spelling of the key, and a Symbol value read into `to:`, draws the same.
#[test]
fn a_symbol_key_is_a_symbol_path() {
    let literal = table_of(&draw("  post :exports, to: \"shop_orders#request_export\"\n"));
    assert_eq!(literal, vec!["POST /exports ShopOrdersController#request_export exports"]);
    for body in [
        "  { exports: \"request_export\" }.each { |path, action| post path, to: \"shop_orders##{action}\" }\n",
        "  { :exports => \"request_export\" }.each { |path, action| post path, to: \"shop_orders##{action}\" }\n",
        "  { \"exports\": :request_export }.each do |path, action|\n    post path, to: \"shop_orders##{action}\"\n  end\n",
    ] {
        assert_eq!(table_of(&draw(body)), literal, "{body}");
    }
}

/// Hash loops of the shapes the aboard app draws (card #15539): an Array value destructured into the action and the
/// route name, and two nested loops whose parameters build a `scope`'s path and `as:` prefix. Rails runs the body once
/// per pair, so the loop draws what its body written out once per pair draws.
const NESTED_HASH_LOOPS: &str = r##"Rails.application.routes.draw do
  { "memory.git" => "", "memoria.git" => "legacy_" }.each do |repository, name_prefix|
    { "boards" => :board_memory_git, "loops" => :loop_memory_git }.each do |prefix, name|
      scope "#{prefix}/:board/#{repository}", controller: "memory_git", format: false, as: "#{name_prefix}#{name}" do
        get "info/refs", action: :info_refs, as: :info_refs
        post "git-upload-pack", action: :upload_pack, as: :upload_pack
      end
    end
  end
  scope "tags/:tag", constraints: { tag: /[a-z0-9_-]+/ }, format: false do
    { "" => %i[show tag_memory_page], "/search" => %i[search tag_memory_search],
      "/history" => %i[history tag_memory_history] }.each do |suffix, (action, name)|
      get "memory#{suffix}", to: "tag_memory_pages##{action}", as: name
    end
  end
end
"##;

/// `NESTED_HASH_LOOPS` written out by hand.
const NESTED_HASH_LOOPS_UNROLLED: &str = r##"Rails.application.routes.draw do
  scope "boards/:board/memory.git", controller: "memory_git", format: false, as: "board_memory_git" do
    get "info/refs", action: :info_refs, as: :info_refs
    post "git-upload-pack", action: :upload_pack, as: :upload_pack
  end
  scope "loops/:board/memory.git", controller: "memory_git", format: false, as: "loop_memory_git" do
    get "info/refs", action: :info_refs, as: :info_refs
    post "git-upload-pack", action: :upload_pack, as: :upload_pack
  end
  scope "boards/:board/memoria.git", controller: "memory_git", format: false, as: "legacy_board_memory_git" do
    get "info/refs", action: :info_refs, as: :info_refs
    post "git-upload-pack", action: :upload_pack, as: :upload_pack
  end
  scope "loops/:board/memoria.git", controller: "memory_git", format: false, as: "legacy_loop_memory_git" do
    get "info/refs", action: :info_refs, as: :info_refs
    post "git-upload-pack", action: :upload_pack, as: :upload_pack
  end
  scope "tags/:tag", constraints: { tag: /[a-z0-9_-]+/ }, format: false do
    get "memory", to: "tag_memory_pages#show", as: :tag_memory_page
    get "memory/search", to: "tag_memory_pages#search", as: :tag_memory_search
    get "memory/history", to: "tag_memory_pages#history", as: :tag_memory_history
  end
end
"##;

/// A Hash loop whose body is more than one `to:` route (a `scope` with options and a block, another loop, an `as:`
/// read from a parameter) or whose value is an Array destructured in the block draws, pair by pair, what its body
/// written out draws.
#[test]
fn a_hash_loop_walks_its_body_once_per_pair() {
    let looped = table_of(NESTED_HASH_LOOPS);
    assert_eq!(looped, table_of(NESTED_HASH_LOOPS_UNROLLED));
    assert_eq!(
        looped,
        vec![
            "GET /boards/:board/memory.git/info/refs MemoryGitController#info_refs board_memory_git_info_refs",
            "POST /boards/:board/memory.git/git-upload-pack MemoryGitController#upload_pack board_memory_git_upload_pack",
            "GET /loops/:board/memory.git/info/refs MemoryGitController#info_refs loop_memory_git_info_refs",
            "POST /loops/:board/memory.git/git-upload-pack MemoryGitController#upload_pack loop_memory_git_upload_pack",
            "GET /boards/:board/memoria.git/info/refs MemoryGitController#info_refs legacy_board_memory_git_info_refs",
            "POST /boards/:board/memoria.git/git-upload-pack MemoryGitController#upload_pack legacy_board_memory_git_upload_pack",
            "GET /loops/:board/memoria.git/info/refs MemoryGitController#info_refs legacy_loop_memory_git_info_refs",
            "POST /loops/:board/memoria.git/git-upload-pack MemoryGitController#upload_pack legacy_loop_memory_git_upload_pack",
            "GET /tags/:tag/memory TagMemoryPagesController#show tag_memory_page",
            "GET /tags/:tag/memory/search TagMemoryPagesController#search tag_memory_search",
            "GET /tags/:tag/memory/history TagMemoryPagesController#history tag_memory_history",
        ],
    );
    // A parameter read only inside `#{…}` is its text, next to an escape or in a heredoc as anywhere in a String.
    for (looped, written) in [
        ("  { a: \"x\" }.each { |path, action| get \"/\\x6#{path}\", to: \"pages##{action}\" }\n",
         "  get \"/\\x06a\", to: \"pages#x\"\n"),
        ("  { a: \"x\" }.each do |path, action|\n    get <<~PATH, to: \"pages##{action}\"\n      /live\n    PATH\n  end\n",
         "  get <<~PATH, to: \"pages#x\"\n    /live\n  PATH\n"),
    ] {
        assert_eq!(table_of(&draw(looped)), table_of(&draw(written)), "{looped}");
    }
}

/// The routes an app of `routes` plus `files` draws, as `table_of` lists them, through the whole-app ingest, where the
/// route files read the app's constants.
fn app_table_of(routes: &str, files: &[(&str, &str)]) -> Result<Vec<String>, String> {
    let routes = routes.to_string();
    let files: Vec<(String, String)> = files.iter().map(|(p, s)| (p.to_string(), s.to_string())).collect();
    std::thread::spawn(move || {
        let mut tree: std::collections::HashMap<std::path::PathBuf, Vec<u8>> = std::collections::HashMap::new();
        tree.insert("config/routes.rb".into(), routes.into_bytes());
        tree.insert("db/schema.rb".into(), b"ActiveRecord::Schema[8.1].define(version: 1) do\nend\n".to_vec());
        for (path, source) in files {
            tree.insert(path.into(), source.into_bytes());
        }
        let app = roundhouse::ingest::ingest_app_from_tree(tree).map_err(|e| e.to_string())?;
        Ok(flatten_routes(&app)
            .into_iter()
            .map(|r| {
                let name = if r.named { r.as_name.as_str() } else { "-" };
                format!("{} {} {}#{} {name}", format!("{:?}", r.method).to_uppercase(), r.path, r.controller.0, r.action)
            })
            .collect())
    })
    .join()
    .expect("ingest thread")
}

/// A key that is an app constant folded to a String is read as its text where the body interpolates it
/// (`"tags/:tag/#{repository}"`): the same routes as the String written in its place. Read anywhere else, where a
/// String and a Symbol could draw differently, the loop stays the located gap.
#[test]
fn a_constant_key_is_read_where_it_is_interpolated() {
    let paths = ("app/models/legacy_paths.rb", "module LegacyPaths\n  GIT_REPOSITORY = \"memoria.git\"\nend\n");
    let controller = ("app/controllers/memory_git_controller.rb", "class MemoryGitController < ActionController::Base\n  def info_refs = head(:ok)\nend\n");
    let looped = draw("  { \"memory.git\" => \"\", LegacyPaths::GIT_REPOSITORY => \"legacy_\" }.each do |repository, name_prefix|\n    get \"tags/:tag/#{repository}/info/refs\", to: \"memory_git#info_refs\", as: \"#{name_prefix}tag_info_refs\"\n  end\n");
    let written = draw("  get \"tags/:tag/memory.git/info/refs\", to: \"memory_git#info_refs\", as: \"tag_info_refs\"\n  get \"tags/:tag/memoria.git/info/refs\", to: \"memory_git#info_refs\", as: \"legacy_tag_info_refs\"\n");
    let table = app_table_of(&looped, &[paths, controller]).expect("the loop ingests");
    assert_eq!(table, app_table_of(&written, &[paths, controller]).expect("the written routes ingest"));
    assert_eq!(table.len(), 2, "{table:?}");
    let whole = draw("  get \"plain\", to: \"pages#plain\"\n  { LegacyPaths::GIT_REPOSITORY => \"show\" }.each { |path, action| get path, to: \"pages##{action}\" }\n");
    assert!(app_table_of(&whole, &[paths]).is_err(), "a constant read as a whole path stays a gap");
}

/// Any other Hash loop stays the located gap it is on main: strict ingest fails, survey keeps the sibling route. That
/// takes in every part the hand-written form could read differently from Ruby (a computed, escaped, repeated or
/// non-String/Symbol key or value, a splat, an empty Hash), every other block (`|pair|`, `|(k, v)|`, a third or
/// block-local parameter, a repeated name), every other body (another option, a parenthesized or interpolated Symbol
/// path, a bare `to:` variable, a second statement, a block method), and the loops Rails itself refuses to draw.
#[test]
fn a_hash_loop_the_walker_cannot_read_stays_a_located_gap() {
    for body in [
        "  { a: \"x\", b: helper }.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\", **more }.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\", a: \"y\" }.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { \"a#{n}\" => \"x\" }.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { 1 => \"x\" }.each { |path, action| get \"p#{path}\", to: \"pages##{action}\" }\n",
        "  { \"a\\x62\": \"x\" }.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  {}.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |pair| get pair.first, to: \"pages#x\" }\n",
        "  { a: \"x\" }.each { |(path, action)| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |path, action, extra| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |path, action; prefix| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |_path, _path| get _path, to: \"pages#show\" }\n",
        "  { a: \"x\" }.each_pair { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.freeze.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each_with_index { |(path, action), i| get path, to: \"pages##{action}\" }\n",
        "  PAIRS.each { |path, action| get path, to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |path, action| get((path), to: \"pages##{action}\") }\n",
        "  { a: \"x\" }.each { |path, action| get :\"#{path}\", to: \"pages##{action}\" }\n",
        "  { a: \"x\" }.each { |path, action| get \"#{other}/#{path}\", to: \"pages##{action}\" }\n",
        "  { a: \"pages#show\" }.each { |path, target| get path, to: target }\n",
        "  { a: \"x\" }.each { |path, action| get path, to: \"pages##{action}\", as: :page }\n",
        "  { a: \"collection\" }.each { |name, level| get name, to: \"pages#show\", on: level }\n",
        "  { a: \"online\" }.each { |name, segment| get name, path: segment, to: \"pages#show\" }\n",
        "  { a: \"x\" }.each { |path, action| with_options(to: \"pages##{action}\") { get path } }\n",
        "  { a: \"x\" }.each { |path, action| resources path, only: :index }\n",
        "  { a: \"x\" }.each do |path, action|\n    action.replace(\"y\")\n    get path, to: \"pages##{action}\"\n  end\n",
        "  { first: \"show\", second: \"seen\" }.each { |p, a| get p, to: \"pages##{a}\", as: :page }\n",
        "  { \"old\" => \"show\" }.each { |p, a| get p, path: \"new\", to: \"pages##{a}\" }\n",
    ] {
        let source = draw(&format!("  get \"plain\", to: \"pages#plain\"\n{body}"));
        assert!(ingest(&source).is_err(), "strict ingest fails loud: {source}");
        let (paths, gaps) = survey_ingest(&source);
        assert_eq!(paths, vec!["/plain"], "the sibling route survives: {source}");
        assert!(
            gaps.iter().any(|m| m.contains("not a literal Array of Strings or Symbols") && m.contains("line 3")),
            "the loop is main's located gap: {gaps:?}"
        );
    }
    // A local holding a Hash is not a Hash written in place, and `using` in the file could refine `each`.
    let local = draw("  pairs = { a: \"x\" }\n  pairs.each { |path, action| get path, to: \"pages##{action}\" }\n");
    let refined = format!(
        "module Iteration\n  refine Hash do\n    def each = yield(:b, \"y\")\n  end\nend\nusing Iteration\n{}",
        draw("  { a: \"x\" }.each { |path, action| get path, to: \"pages##{action}\" }\n")
    );
    for source in [local, refined] {
        assert!(ingest(&source).is_err(), "strict ingest fails loud: {source}");
    }
}

/// The files `routes` emits for `target`, from an app of just those routes, ingested and emitted on a thread of its
/// own (the source registry is per thread). The app is also written to a scratch directory of its own, the fixture
/// a target copies from: Futamura copies the whole fixture tree, so the checkout as fixture made the output follow
/// whatever other tests wrote there meanwhile. Futamura's copy of the route file itself is left out.
fn emitted(routes: String, target: BuildTarget) -> Result<Vec<(String, String)>, String> {
    std::thread::spawn(move || {
        let root = scratch::dir("routes-literal-each-fixture");
        let mut tree: std::collections::HashMap<std::path::PathBuf, Vec<u8>> = std::collections::HashMap::new();
        for (path, source) in [
            ("config/routes.rb", routes.as_str()),
            ("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n"),
            ("app/controllers/application_controller.rb", "class ApplicationController < ActionController::API\nend\n"),
            ("app/controllers/pages_controller.rb", "class PagesController < ApplicationController\n  def show = head(:ok)\n  def seen = head(:ok)\nend\n"),
        ] {
            std::fs::create_dir_all(root.join(path).parent().unwrap()).unwrap();
            std::fs::write(root.join(path), source).unwrap();
            tree.insert(path.into(), source.as_bytes().to_vec());
        }
        let app = roundhouse::ingest::ingest_app_from_tree(tree).map_err(|e| e.to_string());
        let files = app.and_then(|app| roundhouse::project::target_files(&app, &root, target));
        let _ = std::fs::remove_dir_all(&root);
        Ok(files?.into_iter().filter(|(path, _)| !(target == BuildTarget::Futamura && path == "config/routes.rb")).collect())
    })
    .join()
    .expect("emit thread")
}

/// What differs between two emissions: an error on one side, the paths only one side has, and the first file whose
/// text differs, with its first differing line from each.
fn difference(from_loop: &Result<Vec<(String, String)>, String>, by_hand: &Result<Vec<(String, String)>, String>) -> String {
    let (Ok(left), Ok(right)) = (from_loop, by_hand) else {
        return format!("loop: {:?}\nwritten: {:?}\n", from_loop.as_ref().err(), by_hand.as_ref().err());
    };
    let (left, right): (std::collections::BTreeMap<_, _>, std::collections::BTreeMap<_, _>) =
        (left.iter().map(|(p, t)| (p, t)).collect(), right.iter().map(|(p, t)| (p, t)).collect());
    let only = |a: &std::collections::BTreeMap<&String, &String>, b: &std::collections::BTreeMap<&String, &String>| {
        a.keys().filter(|path| !b.contains_key(*path)).take(8).map(|path| path.as_str()).collect::<Vec<_>>().join(", ")
    };
    let mut out = format!("only from the loop: [{}]\nonly from the written routes: [{}]\n", only(&left, &right), only(&right, &left));
    if let Some((path, text)) = left.iter().find(|(path, text)| right.get(*path).is_some_and(|other| other != *text)) {
        let other = right[path];
        // Texts equal once `\r\n` is folded to `\n` and trailing newlines are trimmed differ only in line endings or a
        // final newline, which `lines()` can hide (`"body\n"` and `"body"`) or show as `<end>` (`""` and `"\n"`).
        let fold = |t: &str| t.replace("\r\n", "\n").trim_end_matches('\n').to_string();
        let first = (fold(text) != fold(other))
            .then(|| text.lines().chain(["<end>"]).zip(other.lines().chain(["<end>"])).enumerate().find(|(_, (a, b))| a != b))
            .flatten();
        out += &match first {
            Some((line, (a, b))) => format!("first differing file {path}, line {}:\n  loop:    {a:.200}\n  written: {b:.200}\n", line + 1),
            None => format!(
                "first differing file {path}: {} and {} bytes, the texts differ only in line endings or a final newline\n",
                text.len(),
                other.len()
            ),
        };
    }
    out
}

/// The mismatch message names what differs, including what `lines()` can't show (a final newline, `\r\n` against
/// `\n`, an empty text against one newline), a differing line, and a path only one side emits.
#[test]
fn a_mismatch_message_names_what_differs() {
    let file = |path: &str, text: &str| (path.to_string(), text.to_string());
    for (loop_text, written, sizes) in [("body\n", "body", "5 and 4"), ("", "\n", "0 and 1"), ("a\r\nb", "a\nb", "4 and 3")] {
        let message = difference(&Ok(vec![file("a.rb", loop_text)]), &Ok(vec![file("a.rb", written)]));
        assert!(message.contains(&format!("a.rb: {sizes} bytes")) && message.contains("line endings or a final newline"), "{message}");
    }
    let line = difference(&Ok(vec![file("a.rb", "one\ntwo\n")]), &Ok(vec![file("a.rb", "one\nthree\n")]));
    assert!(line.contains("a.rb, line 2:") && line.contains("loop:    two") && line.contains("written: three"), "{line}");
    let one_sided = difference(&Ok(vec![file("a.rb", "x"), file("b.rb", "y")]), &Ok(vec![file("a.rb", "x")]));
    assert!(one_sided.contains("only from the loop: [b.rb]") && one_sided.contains("only from the written routes: []"), "{one_sided}");
}

/// A literal Hash loop emits exactly what the same routes written out by hand emit, file for file, on every target.
/// The pairs are the fixture above and programs where Rails answers differently from both forms (a scope's segment
/// constraint, a shallow member, a dotted path before its bare one, a format extension, literal path text, and two
/// files Rails refuses to draw): those differences belong to the route reader and router, which the loop only reaches.
#[test]
fn a_hash_loop_emits_what_its_routes_written_out_emit() {
    let pairs = [
        (HASH_LOOPS.to_string(), HASH_LOOPS_UNROLLED.to_string()),
        (draw("  scope constraints: { id: /\\d+/ } do\n    { live: \"show\", ready: \"seen\" }.each do |p, a|\n      get \":id/#{p}\", to: \"pages##{a}\"\n    end\n  end\n"),
         draw("  scope constraints: { id: /\\d+/ } do\n    get \":id/live\", to: \"pages#show\"\n    get \":id/ready\", to: \"pages#seen\"\n  end\n")),
        (draw("  resources :shelves, only: [] do\n    resources :books, only: :show, shallow: true do\n      member do\n        { preview: \"show\" }.each { |p, a| get p, to: \"pages##{a}\" }\n      end\n    end\n  end\n"),
         draw("  resources :shelves, only: [] do\n    resources :books, only: :show, shallow: true do\n      member do\n        get :preview, to: \"pages#show\"\n      end\n    end\n  end\n")),
        (draw("  { json: \"show\", xml: \"seen\" }.each { |p, a| get \"feed.#{p}\", to: \"pages##{a}\" }\n  get \"feed\", to: \"pages#seen\"\n"),
         draw("  get \"feed.json\", to: \"pages#show\"\n  get \"feed.xml\", to: \"pages#seen\"\n  get \"feed\", to: \"pages#seen\"\n")),
        (draw("  { first: \"seen\", \"second\" => :show }.each { |path, action| get path, to: \"pages##{action}\" }\n"),
         draw("  get :first, to: \"pages#seen\"\n  get \"second\", to: \"pages#show\"\n")),
        (draw("  { status: \"show\" }.each { |p, a| get \"help desk/#{p}\", to: \"pages##{a}\" }\n  { \"docs//status\" => \"seen\" }.each { |p, a| get p, to: \"pages##{a}\" }\n"),
         draw("  get \"help desk/status\", to: \"pages#show\"\n  get \"docs//status\", to: \"pages#seen\"\n")),
        (draw("  { health: \"show\" }.each { |p, a| get p, to: \"pages##{a}\" }\n  get \"other\", to: \"pages#seen\", as: :health\n"),
         draw("  get :health, to: \"pages#show\"\n  get \"other\", to: \"pages#seen\", as: :health\n")),
        (draw("  namespace :admin do\n    { health: \"show\" }.each { |p, a| get \"#{p}/:controller/:action\", to: \"pages##{a}\" }\n  end\n"),
         draw("  namespace :admin do\n    get \"health/:controller/:action\", to: \"pages#show\"\n  end\n")),
        (draw("  { \"memory.git\" => \"\", \"memoria.git\" => \"legacy_\" }.each do |repo, prefix|\n    { \"boards\" => :board_git, \"loops\" => :loop_git }.each do |seg, name|\n      scope \"#{seg}/:board/#{repo}\", controller: \"pages\", format: false, as: \"#{prefix}#{name}\" do\n        get \"info/refs\", action: :show, as: :refs\n      end\n    end\n  end\n  { \"\" => %i[show page_memory], \"/seen\" => %i[seen page_seen] }.each do |suffix, (action, name)|\n    get \"memory#{suffix}\", to: \"pages##{action}\", as: name\n  end\n"),
         draw("  scope \"boards/:board/memory.git\", controller: \"pages\", format: false, as: \"board_git\" do\n    get \"info/refs\", action: :show, as: :refs\n  end\n  scope \"loops/:board/memory.git\", controller: \"pages\", format: false, as: \"loop_git\" do\n    get \"info/refs\", action: :show, as: :refs\n  end\n  scope \"boards/:board/memoria.git\", controller: \"pages\", format: false, as: \"legacy_board_git\" do\n    get \"info/refs\", action: :show, as: :refs\n  end\n  scope \"loops/:board/memoria.git\", controller: \"pages\", format: false, as: \"legacy_loop_git\" do\n    get \"info/refs\", action: :show, as: :refs\n  end\n  get \"memory\", to: \"pages#show\", as: :page_memory\n  get \"memory/seen\", to: \"pages#seen\", as: :page_seen\n")),
    ];
    for (looped, written) in pairs {
        for &target in BuildTarget::TRANSPILE {
            let (from_loop, by_hand) = (emitted(looped.clone(), target), emitted(written.clone(), target));
            if let (Err(error), Ok(_)) = (&from_loop, &by_hand) {
                panic!("{target:?}: the loop failed where the written routes emit: {error}\n{looped}");
            }
            if from_loop != by_hand {
                panic!("{target:?}: the loop emits other files than the written routes\n{}{looped}", difference(&from_loop, &by_hand));
            }
        }
    }
}

/// Main's tables (its `dump_routes`) for the programs below; Rails draws the same.
const LANDING: &[&str] = &["GET / PagesController#show landing"];
const HEALTH: &[&str] = &["GET /health PagesController#show health"];

/// Route forms outside a Hash loop read as they do on main, where a Symbol held in a local is not read as a path:
/// the programs an earlier reading of loop variables changed (an indexed write, a String key beside a Symbol key, an
/// escaped Symbol), and their neighbors. Rails draws the first three at `/`, as main does.
#[test]
fn route_forms_outside_a_hash_loop_read_as_before() {
    for (body, expected) in [
        ("  paths = { landing: :preview }\n  paths[:landing] = \"/\"\n  path = paths[:landing]\n  get path, to: \"pages#show\", as: :landing\n", LANDING),
        ("  paths = { \"landing\" => :preview, landing: \"/\" }\n  path = paths[:landing]\n  get path, to: \"pages#show\", as: :landing\n", LANDING),
        ("  path = :\"\\x2f\"\n  get path, to: \"pages#show\", as: :landing\n", LANDING),
        ("  path = \"health\"\n  get path, to: \"pages#show\"\n", HEALTH),
        ("  get :health, to: \"pages#show\"\n", HEALTH),
        ("  %w[health].each { |path| get path, to: \"pages#show\" }\n", HEALTH),
    ] {
        assert_eq!(table_of(&draw(body)), expected, "{body}");
    }
}

/// Rails 8.1.4 draws `HASH_LOOPS` as `HASH_LOOPS_RAILS` lists it, in an initialized app with `load_defaults 8.1`.
#[test]
fn rails_draws_the_hash_loops_as_listed() {
    let oracle = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/support/rails_oracle.rb");
    let script = format!(
        r##"require {oracle:?}
unless RailsOracle.available?("railties", "actionpack")
  warn "skipping Rails control: #{{RailsOracle.label}} with railties and actionpack is required"
  exit 77
end
RailsOracle.activate("railties", "actionpack")
require "rails"
require "action_controller/railtie"
class ControlApp < Rails::Application
  config.load_defaults 8.1
  config.eager_load = false
  config.secret_key_base = "routes-literal-each-control"
  config.logger = Logger.new(File::NULL)
end
ControlApp.initialize!
routes = ActionDispatch::Routing::RouteSet.new
routes.draw {{ instance_eval(ARGV[0].sub(/\A.*?draw do\n/m, "").sub(/end\n\z/, "")) }}
routes.routes.each do |r|
  puts [r.verb, r.path.spec.to_s, "#{{r.defaults[:controller]}}##{{r.defaults[:action]}}", r.name || "-"].join(" ")
end
"##
    );
    let output = std::process::Command::new("ruby").args(["-e", &script, HASH_LOOPS]).output().expect("Rails control");
    let stderr = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(77) {
        prerequisite::missing(stderr.trim());
        return;
    }
    assert!(output.status.success(), "{stderr}");
    assert_eq!(String::from_utf8_lossy(&output.stdout), HASH_LOOPS_RAILS);
}

/// The issue's fixture, emitted and run. Every route but `/plain` sits
/// inside a loop; an all-looped draw block must still emit a RouteTable.
#[test]
fn looped_routes_answer_as_in_rails() {
    let looped = r#"Rails.application.routes.draw do
  %w[alpha beta].each { |page| get page, to: "pages##{page}" }
  [:widgets, :gadgets].each do |name|
    resources name, only: :index
  end
  get "plain", to: "pages#plain"
end
"#;
    let all_looped = "Rails.application.routes.draw do\n  %w[alpha beta plain].each { |page| get page, to: \"pages##{page}\" }\nend\n";
    let hash_looped = r#"Rails.application.routes.draw do
  { alpha: "alpha", "docs/beta" => "beta" }.each do |path, action|
    get path, to: "pages##{action}"
  end
  { plain: "plain" }.each { |path, action| get "x/#{path}", to: "pages##{action}" }
end
"#;
    let cases: [(&str, &[(&str, &str)]); 3] = [
        (
            looped,
            &[
                ("/alpha", "alpha"),
                ("/beta", "beta"),
                ("/widgets", "widgets"),
                ("/gadgets", "gadgets"),
                ("/plain", "plain"),
            ],
        ),
        (all_looped, &[("/alpha", "alpha"), ("/beta", "beta"), ("/plain", "plain")]),
        (hash_looped, &[("/alpha", "alpha"), ("/docs/beta", "beta"), ("/x/plain", "plain")]),
    ];
    for (routes, expected) in cases {
        let checks: String = expected
            .iter()
            .map(|(path, body)| format!("check.({path:?}, {body:?})\n"))
            .collect();
        emit_and_run::empty_app()
            .write("db/schema.rb", "ActiveRecord::Schema[8.1].define(version: 1) do\nend\n")
            .write(
                "app/controllers/application_controller.rb",
                "class ApplicationController < ActionController::API\nend\n",
            )
            .write(
                "app/controllers/pages_controller.rb",
                "class PagesController < ApplicationController\n  def alpha = render(plain: \"alpha\")\n  def beta = render(plain: \"beta\")\n  def plain = render(plain: \"plain\")\nend\n",
            )
            .write(
                "app/controllers/widgets_controller.rb",
                "class WidgetsController < ApplicationController\n  def index = render(plain: \"widgets\")\nend\n",
            )
            .write(
                "app/controllers/gadgets_controller.rb",
                "class GadgetsController < ApplicationController\n  def index = render(plain: \"gadgets\")\nend\n",
            )
            .write("config/routes.rb", routes)
            .run_ruby(&format!(
                r##"
require "stringio"
check = lambda do |path, expected|
  status, _headers, body = Main.run_rack("REQUEST_METHOD" => "GET", "PATH_INFO" => path, "QUERY_STRING" => "", "rack.input" => StringIO.new(""))
  text = +""
  body.each {{ |part| text << part }}
  raise "#{{path}}: expected 200 #{{expected.inspect}}, got #{{status}} #{{text.inspect}}" unless status == 200 && text == expected
end
{checks}puts "ALL OK"
"##
            ))
            .assert_passes();
    }
}

/// A `mount` of a real literal-source engine, written once inside a
/// literal-each loop (rubys/roundhouse#1027, CodeRabbit on #1027).
/// `ingest_literal_each` walks the loop body with `ingest_route_body`
/// directly, without raising `mount_scope_depth` the way every other
/// block walker does (`if`/`unless` arms, `constraints`/`member`/
/// `collection`/`devise_scope`, and the generic `block_entries` for
/// `namespace`/`scope`/concern blocks all increment it before
/// recursing). So a `mount` inside the loop is read as if it were
/// top-level: on a 2+-element loop the first iteration's mount
/// succeeds and claims the engine in `mounted_engines`, and the second
/// then hits the check meant for two *separate* top-level `mount`
/// statements of the same engine, reporting "mounting the same engine
/// class more than once" — even though this is one `mount` call,
/// executed twice by the loop. Rails would not boot this app either
/// (both mounts get the same default route name, from the same engine
/// class, since this feature does not compose `as:`), but it fails
/// the same way on every iteration, not after silently serving the
/// first one. Matching that, and matching every sibling block walker,
/// a `mount` inside the loop is a located gap on every iteration, not
/// a partial mount.
#[test]
fn a_mount_inside_a_literal_each_loop_is_a_located_gap_on_every_iteration() {
    let root = scratch::dir(&format!("roundhouse-routes-literal-each-mount-{}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    let app_dir = root.join("app");
    for (path, source) in [
        (
            "app/controllers/widgets_controller.rb",
            "class WidgetsController < ActionController::Base\n  def index\n    render plain: \"widgets\"\n  end\nend\n",
        ),
        ("db/schema.rb", "ActiveRecord::Schema[8.1].define do\nend\n"),
        (
            "Gemfile.lock",
            "PATH\n  remote: vendor/catalog\n  specs:\n    catalog (0.1.0)\n\nDEPENDENCIES\n  catalog!\n",
        ),
        (
            "vendor/catalog/lib/catalog/engine.rb",
            "module Catalog\n  class Engine < Rails::Engine\n    isolate_namespace Catalog\n  end\nend\n",
        ),
        (
            "vendor/catalog/app/controllers/catalog/products_controller.rb",
            "module Catalog\n  class ProductsController < ActionController::Base\n    def index\n      render plain: \"products\"\n    end\n  end\nend\n",
        ),
        (
            "vendor/catalog/config/routes.rb",
            "Catalog::Engine.routes.draw do\n  get \"/products\", to: \"products#index\"\nend\n",
        ),
        (
            "config/routes.rb",
            "Rails.application.routes.draw do\n  get \"/widgets\", to: \"widgets#index\"\n  %w[a b].each { |x| mount Catalog::Engine, at: \"/catalog\" }\nend\n",
        ),
    ] {
        let file = app_dir.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, source).unwrap();
    }

    let (built, _) = roundhouse::ingest::prism::scope(|| roundhouse::ingest::ingest_app(&app_dir));
    let _ = std::fs::remove_dir_all(&root);
    let app = built.expect("ingest the app (mount gaps are diagnostics, not IngestErrors)");

    let gaps: Vec<&str> = app.routes.diagnostics.iter().map(|d| d.message.as_str()).collect();
    assert_eq!(
        gaps.iter().filter(|m| m.contains("only top-level literal engine mounts are composed")).count(),
        2,
        "every iteration's mount is a located gap, not just a second/duplicate one: {gaps:?}"
    );
    assert!(
        !gaps.iter().any(|m| m.contains("mounting the same engine class more than once")),
        "the loop's mount must not be read as two separate top-level mounts: {gaps:?}"
    );

    let routes = flatten_routes(&app);
    assert!(
        routes.iter().any(|r| r.path == "/widgets"),
        "the unlooped sibling route survives: {routes:?}"
    );
    assert!(
        !routes.iter().any(|r| r.path.starts_with("/catalog")),
        "neither loop iteration's mount should partially succeed: {routes:?}"
    );
}
