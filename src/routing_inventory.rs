//! R1b: executable routing policy, confined to test/controller builds.
#![deny(clippy::all)]
mod syntax;
mod weights;
use rune::execution::{error::Refusal, execute::Executor, frontend, heap::Store, value::Type};
use rune::{Context, Diagnostics, Hash, Source, Sources, TypeHash};
use serde_json::{Value as Json, json};
use std::{
	collections::{BTreeMap, BTreeSet},
	path::Path,
};

pub(crate) type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
	Typed,
	DynamicOutput,
	StringInput,
	TreeInput,
	Awaited,
	HostValue,
}
#[derive(Clone, Copy, Debug)]
struct HostPolicy {
	path: &'static str,
	args: &'static str,
	class: Class,
	producer: bool,
	input: &'static str,
	output: &'static str,
}
#[cfg(feature = "cross-verification")]
pub(crate) fn host_path_arguments() -> BTreeMap<&'static str, (&'static str, bool)> {
	host_policy()
		.into_iter()
		.filter(|row| row.class != Class::HostValue)
		.map(|row| (row.path, (row.args, row.class == Class::Awaited)))
		.collect()
}
fn host_policy() -> Vec<HostPolicy> {
	let mut rows = Vec::new();
	let mut add = |paths: &'static str, args, class, input, output| {
		for path in paths.split_whitespace() {
			rows.push(HostPolicy {
				path,
				args,
				class,
				producer: matches!(
					path,
					"process::run_bytes"
						| "fs::read_bytes"
						| "http::get_bytes"
						| "http::request_bytes"
				),
				input,
				output,
			});
		}
	};
	add(
		"json::parse",
		"\"{}\"",
		Class::DynamicOutput,
		"&str",
		"owned-output: consuming Result<JSON tree,String>, direct Store construction",
	);
	add(
		"std::csv::parse",
		r#""a,b""#,
		Class::DynamicOutput,
		"&str",
		"Result<Vec<Vec<String>>,String>",
	);
	add(
		"std::csv::numbers",
		r#"["x"],"1""#,
		Class::TreeInput,
		"(OwnedTreeInput,&str)",
		"Result<Object<Vec<f64>>,String>",
	);
	add(
		"std::csv::stringify",
		r#"[["a","b"]]"#,
		Class::TreeInput,
		"OwnedTreeInput",
		"Result<String,String>",
	);
	add(
		"io::stdin",
		"",
		Class::Typed,
		"none",
		"Result<String,String>",
	);
	add(
		"io::eprint web::decode_component fs::read fs::exists fs::absolute fs::mkdir fs::mkdir_all fs::remove_file fs::remove_dir fs::remove_dir_all path::parent path::file_name path::file_stem path::extension path::is_absolute time::parse",
		"\"\"",
		Class::Typed,
		"&str",
		"closed scalar/Option/Result",
	);
	add(
		"fs::cwd fs::temp_dir path::separator time::now_ms time::monotonic_ms time::monotonic_ns",
		"",
		Class::Typed,
		"none",
		"closed scalar/Result",
	);
	add(
		"fs::copy fs::rename path::join path::with_extension text::find",
		"\"\",\"\"",
		Class::Typed,
		"(&str,&str)",
		"closed scalar/Option/Result",
	);
	add(
		"time::format",
		"0,\"\",\"\"",
		Class::Typed,
		"(i64,&str,&str)",
		"Result<String,String>",
	);
	add(
		"time::rfc3339",
		"0,\"\"",
		Class::Typed,
		"(i64,&str)",
		"Result<String,String>",
	);
	add("text::group_digits", "1", Class::Typed, "i64", "String");
	add(
		"json::stringify",
		"()",
		Class::TreeInput,
		"OwnedTreeInput: bounded owned tree including Bytes",
		"Result<String,String>",
	);
	add(
		"process::run_bytes",
		"\"\",[],#{}",
		Class::TreeInput,
		"Value args/options",
		"process result with Bytes stdout and stderr",
	);
	add(
		"process::run",
		"\"\",[],#{}",
		Class::TreeInput,
		"(&str, owned args, owned options with String or Bytes input)",
		"certified owned process result",
	);
	add(
		"process::exit",
		"0",
		Class::Typed,
		"i64",
		"Result<(),String>",
	);
	add(
		"web::escape_html",
		"\"\"",
		Class::Typed,
		"&str",
		"String or runtime stop (Result<String,VmError>)",
	);
	add(
		"web::parse_form",
		"()",
		Class::StringInput,
		"String, Bytes or payload-free rejection",
		"Result<Object<String>,String>",
	);
	add(
		"web::response",
		"200,\"\",\"text/plain\",#{}",
		Class::TreeInput,
		"status, String or Bytes body, content type, owned headers",
		"certified response with String or Bytes body and header values",
	);
	add(
		"web::html web::text",
		"200,()",
		Class::StringInput,
		"(i64, String, Bytes or payload-free rejection)",
		"certified response with String or Bytes body",
	);
	add(
		"fs::read_bytes",
		"\"\"",
		Class::DynamicOutput,
		"&str",
		"Result<Bytes,String>",
	);
	add(
		"fs::write_new fs::write fs::append",
		"\"\",\"\"",
		Class::StringInput,
		"(&str, String, Bytes or payload-free rejection)",
		"Result<(),String>",
	);
	add(
		"fs::metadata",
		"\"\"",
		Class::DynamicOutput,
		"&str",
		"certified owned object result",
	);
	add(
		"fs::read_dir",
		"\"\"",
		Class::DynamicOutput,
		"&str",
		"certified owned string-list result",
	);
	add(
		"time::parts",
		"0,\"\"",
		Class::DynamicOutput,
		"(i64,&str)",
		"certified owned object result",
	);
	add(
		"time::from_parts",
		"#{},\"\"",
		Class::TreeInput,
		"Object: outside typed input set",
		"Result<i64,String>",
	);
	add(
		"time::sleep",
		"0",
		Class::Awaited,
		"i64",
		"direct host wait on the session runtime",
	);
	add(
		"text::split_max",
		"\"\",1",
		Class::DynamicOutput,
		"(&str,i64)",
		"certified owned string-list result",
	);
	add(
		"env::args",
		"",
		Class::DynamicOutput,
		"none",
		"certified owned string-list",
	);
	add(
		"env::var",
		"\"\"",
		Class::DynamicOutput,
		"&str",
		"certified owned optional-string result",
	);
	add(
		"env::home_dir",
		"",
		Class::DynamicOutput,
		"none",
		"certified owned optional-string result",
	);
	add(
		"env::vars",
		"",
		Class::DynamicOutput,
		"none",
		"certified owned object result",
	);
	add(
		"http::get",
		"\"\"",
		Class::Awaited,
		"&str",
		"tracked future",
	);
	add(
		"http::request",
		"\"GET\",\"\",#{}",
		Class::Awaited,
		"owned options with String or Bytes body",
		"tracked future",
	);
	add(
		"http::get_bytes",
		"\"\"",
		Class::Awaited,
		"&str",
		"response with Bytes body",
	);
	add(
		"http::request_bytes",
		"\"GET\",\"\",#{}",
		Class::Awaited,
		"Value options",
		"response with Bytes body",
	);
	add(
		"interchange::Dense::shape interchange::Dense::names interchange::Dense::dtype",
		"",
		Class::HostValue,
		"checked &Dense host value",
		"certified builtin result",
	);
	add(
		"interchange::Dense::<DISPLAY_FMT>",
		"",
		Class::HostValue,
		"checked &Dense and bounded Formatter",
		"bounded display String",
	);
	rows
}
fn context() -> Result<(
	Context,
	crate::lifecycle::Lifecycle,
	Vec<crate::host::HostFunction>,
)> {
	context_with_parity_fault(false)
}
fn context_with_parity_fault(
	remove: bool,
) -> Result<(
	Context,
	crate::lifecycle::Lifecycle,
	Vec<crate::host::HostFunction>,
)> {
	let life = crate::lifecycle::Lifecycle::new(true)?;
	let mut c = Context::with_default_modules()?;
	let mut names = crate::install_core(&mut c)?;
	names.extend(crate::fs::install(&mut c)?);
	names.extend(crate::path::install(&mut c)?);
	names.extend(crate::time::install(&mut c)?);
	if remove {
		let mut module = rune::Module::with_crate("text")?;
		// Same witness result, ordinary registration without the typed certificate.
		module
			.function("group_digits", |v: i64| v.to_string())
			.build()?;
		c.install(module)?;
	} else {
		names.extend(crate::text::install(&mut c)?);
	}
	names.extend(crate::env::install(&mut c, std::sync::Arc::from([]))?);
	let http = crate::http::State::default();
	names.extend(crate::http::install(&mut c, &http, life.scope("http"))?);
	Ok((c, life, names))
}
fn sources(text: &str) -> Sources {
	let mut s = Sources::new();
	s.insert(Source::new("routing.rn", text).unwrap()).unwrap();
	s
}
fn compile(
	c: &Context,
	text: &str,
) -> std::result::Result<frontend::Program, rune::execution::error::Error> {
	frontend::compile(&mut sources(text), c, &mut Diagnostics::new(), 1)
}
fn host_inventory(root: &Path) -> Result<Json> {
	let (c, life, names) = context()?;
	let policies = host_policy();
	let mut keys = BTreeSet::new();
	let mut rows = Vec::new();
	let actual = syntax::registrations(root)?;
	let templates = syntax::registration_templates(root)?;
	let unary_file = "adapters/candle/src/tensor_ops.rs";
	let unary_class = "file-unary-producer";
	let unary: Vec<_> = actual.iter().filter(|r| r.class == unary_class).collect();
	let methods: Vec<_> = unary.iter().map(|r| r.path.as_str()).collect();
	assert!(
		unary
			.iter()
			.all(|r| r.file == unary_file && r.owner.is_empty())
	);
	assert_eq!(
		methods,
		[
			"exp", "log", "sqrt", "sqr", "abs", "neg", "recip", "tanh", "relu", "gelu", "gelu_erf",
			"silu", "sin", "cos", "floor", "ceil", "round", "sign", "erf",
		]
	);
	let mut unary_templates = templates.iter().filter(|r| r.class == unary_class);
	assert!(unary_templates.next().is_some_and(|r| r.file == unary_file));
	assert!(unary_templates.next().is_none());
	let candle_paths = |base: &[&str]| {
		base.iter()
			.map(|s| (*s).to_owned())
			.chain(methods.iter().map(|name| format!("candle::Tensor::{name}")))
			.collect::<Vec<_>>()
	};

	for r in templates
		.iter()
		.filter(|r| !r.file.starts_with("src/") && r.class != unary_class)
	{
		assert_eq!(
			r.class, "undeclared",
			"adapter template enrolled without a routing review: {}",
			r.file
		);
	}
	let base: BTreeMap<_, _> = actual
		.iter()
		.filter(|r| r.file.starts_with("src/"))
		.map(|r| (r.path.clone(), r.class.as_str()))
		.collect();
	let expected: BTreeSet<_> = policies.iter().map(|p| p.path.to_owned()).collect();
	let observed: BTreeSet<_> = base.keys().cloned().collect();
	if observed != expected {
		return Err(format!(
			"unclassified/missing production host registrations: added {:?}; missing {:?}",
			observed.difference(&expected).collect::<Vec<_>>(),
			expected.difference(&observed).collect::<Vec<_>>()
		)
		.into());
	}
	let help: BTreeSet<_> = names
		.iter()
		.map(|p| p.path.as_str())
		.filter(|p| *p != "interchange::Dense")
		.collect();
	let mut declared: BTreeSet<_> = policies
		.iter()
		.map(|p| p.path)
		.filter(|p| !p.contains("<DISPLAY_FMT>"))
		.collect();
	if cfg!(feature = "test-support") {
		for p in &help {
			if p.starts_with("rnx_test::") {
				declared.insert(p);
			}
		}
	}
	assert_eq!(
		help, declared,
		"help and real live registrations must not drift"
	);
	let runtime = c.runtime()?;
	for p in policies {
		assert!(keys.insert(p.path), "duplicate host policy");
		let class = match p.class {
			Class::Typed => "typed",
			Class::DynamicOutput => "dynamic-output",
			Class::StringInput => "string-input",
			Class::TreeInput => "tree-input",
			Class::Awaited => "awaited",
			Class::HostValue => "host-value",
		};
		assert_eq!(
			base[p.path], class,
			"{} enrollment changed without a routing policy",
			p.path
		);
		let hash = if p.path == "interchange::Dense::<DISPLAY_FMT>" {
			Hash::associated_function(
				crate::interchange::Dense::HASH,
				rune::runtime::Protocol::DISPLAY_FMT.hash,
			)
		} else if let Some(name) = p.path.strip_prefix("interchange::Dense::") {
			Hash::associated_function(crate::interchange::Dense::HASH, Hash::ident(name))
		} else {
			let mut parts = p.path.split("::");
			let item = rune::ItemBuf::with_crate_item(parts.next().unwrap(), parts)?;
			Hash::type_hash(&item)
		};
		assert!(
			runtime.function(&hash).is_some(),
			"missing live handler {}",
			p.path
		);
		let source = if p.class == Class::HostValue {
			Some("pub fn main(){interchange::Dense}".to_owned())
		} else {
			Some(format!("pub fn main(){{{}({})}}", p.path, p.args))
		};
		let verdict = if let Some(s) = &source {
			let observed = compile(&c, s);
			match p.class {
				Class::Typed | Class::DynamicOutput | Class::StringInput | Class::TreeInput => {
					assert!(observed.is_ok(), "{}: {:?}", p.path, observed.err());
					"conditional-admission"
				}
				Class::Awaited => {
					assert_eq!(
						observed.err().and_then(|e| e.refusal),
						Some(Refusal::AwaitRequired),
						"{}",
						p.path
					);
					let mut domain = rune::execution::domain::ProgramDomain::new(
						Default::default(),
						Default::default(),
						c.execution_runtime()?,
					)
					.map_err(|e| format!("{e:?}"))?;
					let mut src = sources(&format!(
						"pub async fn main(s){{let r={}({}).await;(#{{}},r)}}",
						p.path, p.args
					));
					let result =
						domain.compile_session(&c, &mut src, &mut Diagnostics::new(), 1, &[], &[]);
					if p.producer {
						assert_eq!(result.err().and_then(|e| e.refusal), Some(Refusal::Native));
						let file = format!("pub async fn main(){{{}({}).await}}", p.path, p.args);
						assert!(
							frontend::compile_file(
								&mut sources(&file),
								&c,
								&mut Diagnostics::new(),
								1
							)
							.is_ok(),
							"{}",
							p.path
						);
					} else {
						assert!(result.is_ok(), "{}: {:?}", p.path, result.err());
					}
					"direct-await-only; bare call requires await"
				}
				Class::HostValue => {
					assert_eq!(
						observed.err().and_then(|e| e.refusal),
						Some(Refusal::OpaqueEntry),
						"{}",
						p.path
					);
					"checked-session-only; non-session refusal:OpaqueEntry"
				}
			}
		} else {
			"not-reachable:opaque-receiver"
		};
		rows.push(json!({"path":p.path,"hash":hash.to_string(),"signature_class":class,"input_shape":p.input,"output_shape":p.output,"verdict":verdict,"source":source}));
	}
	let adapters: Vec<_> = actual
		.iter()
		.filter(|r| !r.file.starts_with("src/"))
		.collect();
	assert!(!adapters.is_empty());
	let mut enrolled = adapters
		.iter()
		.filter(|r| r.class != "undeclared" && r.class != unary_class)
		.map(|r| {
			(
				r.file.as_str(),
				r.owner.as_str(),
				r.class.as_str(),
				r.declaration.as_str(),
			)
		})
		.collect::<Vec<_>>();
	enrolled.sort_unstable();
	assert_eq!(
		enrolled,
		[
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"file-names-producer",
				"m . file_names_producer (\"to_dense\" , to_dense , checked_export)"
			),
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"file-pair-producer",
				"m . file_pair_producer (\"forward\" , forward , dense_credit :: forward)"
			),
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"file-path-constructor",
				"m . file_path_constructor (\"load\" , load , dense_credit :: model_bytes)"
			),
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"host-value",
				"m . opaque_method :: < Mlp , _ , _ > (\"dims\" , mlp_dims , Some (rune :: host :: OutputCertificate :: I64_TRIPLE) ,)"
			),
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"host-value",
				"m . opaque_type :: < Tensor > (dense_credit :: tensor_bytes , tensor_display)"
			),
			(
				"adapters/candle/src/lib.rs",
				"build_common",
				"opaque-shared-constructor",
				"m . opaque_shared_constructor (\"from_dense\" , from_dense , dense_credit :: convert)"
			),
			(
				"adapters/candle/src/tensor_ops.rs",
				"build",
				"host-value",
				"m . opaque_method :: < Tensor , _ , _ > (\"elem_count\" , elem_count , None)"
			),
			(
				"adapters/candle/src/tensor_ops.rs",
				"build",
				"host-value",
				"m . opaque_method :: < Tensor , _ , _ > (\"rank\" , rank , None)"
			),
			(
				"adapters/plot/src/lib.rs",
				"build",
				"tree-input",
				"module . host_function_binary_tree (\"svg\" , | page : Value | svg (Input :: Vm (& page)) , | page : OwnedTreeInput | svg (Input :: owned (& page)) ,)",
			),
			(
				"adapters/plot/src/lib.rs",
				"build",
				"tree-input",
				"module . host_function_binary_trees (\"text_width\" , | text : & str , font : Value , size : Value | Input :: Vm (& font) . measure (text , Input :: Vm (& size)) , | text : & str , font : OwnedTreeInput , size : OwnedTreeInput | { Input :: owned (& font) . measure (text , Input :: owned (& size)) } , None ,)",
			),
			(
				"adapters/plot/src/lib.rs",
				"build",
				"tree-input",
				"module . host_function_producer_trees (\"png\" , | page : Value , scale : & str | png (Input :: Vm (& page) , scale) , png_owned , PNG_RESULT ,)",
			),
			(
				"adapters/plot/src/picture.rs",
				"install",
				"host-value",
				"module . opaque_type :: < Picture > (Picture :: charge , Picture :: display)",
			),
			(
				"adapters/plot/src/picture.rs",
				"install",
				"opaque-result-factory",
				"module . opaque_tree_result_function (\"show\" , | page | Picture :: draw (Input :: Vm (& page)) , | page | Ok (Picture :: draw (Input :: owned (& page))) ,)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_2",
				"file-bool-builder",
				"m . function_meta (f_126ab340_d_array__ops__sort__options__sortmultipleoptions)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_2",
				"file-bool-builder",
				"m . function_meta (f_832c5584_d_array__ops__sort__options__sortmultipleoptions)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_2",
				"file-bool-builder",
				"m . function_meta (f_b7f86421_d_array__ops__sort__options__sortmultipleoptions)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_2",
				"file-bool-builder",
				"m . function_meta (f_df4b44ba_d_array__ops__sort__options__sortmultipleoptions)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_2",
				"file-value-factory",
				"m . function_meta (f_8011afff_d_array__ops__sort__options__sortmultipleoptions)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_3",
				"opaque-factory",
				"m . function_meta (f_67f62ad3___empty_polars_core__frame__dataframe__dataframe)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_3",
				"opaque-method",
				"m . function_meta (f_d8d3a8e8___width_polars_core__frame__dataframe__dataframe)",
			),
			(
				"adapters/polars/src/generated/functions.rs",
				"install_3",
				"opaque-result-method",
				"m . function_meta (f_bc8385b3__height_polars_core__frame__dataframe__dataframe)",
			),
			(
				"adapters/polars/src/generated/support.rs",
				"install",
				"host-value",
				"m . opaque_type :: < Error > (error_bytes , Error :: display)",
			),
			(
				"adapters/polars/src/generated/support.rs",
				"install",
				"opaque-method",
				"m . function_meta (error_kind)",
			),
			(
				"adapters/polars/src/lib.rs",
				"build_common",
				"file-opaque-result-factory",
				"m . file_opaque_result_function (\"read_csv\" , read_csv_either , read_csv_checked , read_csv_file)",
			),
			(
				"adapters/polars/src/lib.rs",
				"build_common",
				"file-pair-producer",
				"m . file_pair_producer_to (\"with_dense\" , dense :: with_dense , dense :: checked_with_dense)",
			),
			(
				"adapters/polars/src/lib.rs",
				"build_common",
				"host-value",
				"m . opaque_type :: < DataFrame > (dataframe_bytes , display_fmt)",
			),
			(
				"adapters/polars/src/lib.rs",
				"build_common",
				"opaque-columns-producer",
				"m . opaque_columns_producer (\"to_dense\" , dense :: to_dense , dense :: checked :: convert)",
			),
			(
				"adapters/polars/src/lib.rs",
				"build_common",
				"opaque-result-factory",
				"m . opaque_result_function (\"read_csv\" , read_csv_either , read_csv_checked)",
			),
		],
		"added, missing or changed adapter host enrollment",
	);
	let mut counts = BTreeMap::new();
	for r in &rows {
		*counts
			.entry(r["verdict"].as_str().unwrap())
			.or_insert(0usize) += 1;
	}
	life.close()?;
	Ok(
		json!({"rows":rows,"counts":counts,"registration_evidence":actual,"registration_templates":templates,"rust_function_shapes":syntax::function_shapes(root)?,"adapter_registrations":adapters,
			"adapter_enrollments":{
				"plot":{"source_sites":enrolled.iter().filter(|site| site.0.starts_with("adapters/plot/")).count(),
					"paths":["plot::text_width","plot::svg","plot::png","plot::Picture","plot::show"],
					"display":"Picture has a label and an optional notebook PNG",
					"admission":"the opaque picture factory requires a session and the PNG bytes producer requires a file"},
				"candle":{"source_sites":enrolled.iter().filter(|site| site.0.starts_with("adapters/candle/")).count()+methods.len(),"paths":candle_paths(&["candle::Mlp::load","candle::Mlp::dims","candle::Mlp::forward","candle::Tensor","candle::Tensor::from_dense","candle::Tensor::rank","candle::Tensor::elem_count","candle::Tensor::to_dense"]),"display":"Tensor has a display; Mlp has none","file_only":candle_paths(&["candle::Mlp::load","candle::Mlp::dims","candle::Mlp::forward","candle::Tensor::to_dense"]),"checked_file":candle_paths(&["candle::Mlp::load","candle::Mlp::dims","candle::Mlp::forward","candle::Tensor::from_dense","candle::Tensor::rank","candle::Tensor::elem_count","candle::Tensor::to_dense"]),"admission":"Mlp requires a sealed synchronous file main; Tensor also supports sessions"},"polars":{"source_sites":enrolled.iter().filter(|site| site.0.starts_with("adapters/polars/")).count(),"paths":["polars::DataFrame","polars::DataFrame::empty","polars::DataFrame::width","polars::DataFrame::height","polars::DataFrame::to_dense","polars::DataFrame::with_dense","polars::SortMultipleOptions::new","polars::SortMultipleOptions::with_order_descending","polars::Error","polars::Error::kind","polars::read_csv"],"display":"opaque_type also installs the internal display adapter","checked_file":["polars::read_csv","polars::DataFrame::width","polars::DataFrame::to_dense","polars::DataFrame::with_dense","polars::SortMultipleOptions::new","polars::SortMultipleOptions::with_order_descending"],"admission":"only listed checked_file sites in a sealed file main; other sites require a session"}},
			"adapter_rule":"only the listed sites enroll for execution. Other adapter registrations remain undeclared"}),
	)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Route {
	Direct,
	Fallback,
	Blocked,
}
struct Entry {
	name: &'static str,
	route: Route,
	file: &'static str,
	owner: &'static str,
	call: &'static str,
	needs: &'static str,
}
fn entries() -> Vec<Entry> {
	use Route::*;
	vec![
		Entry {
			name: "column-stock-scalar-fallback",
			route: Blocked,
			file: "src/column/scalar.rs",
			owner: "new",
			call: "CALL Vm::new",
			needs: "explicit worker budget, one caller debit after join; opaque outer scripts remain legacy with no host certificate",
		},
		Entry {
			name: "file-run",
			route: Fallback,
			file: "src/runner.rs",
			owner: "run_loaded",
			call: "CALL execution::run",
			needs: "automatic file admission with entry/root/result/error/budget/lifecycle adapters",
		},
		Entry {
			name: "module-and-project-sources",
			route: Fallback,
			file: "src/runner/execution.rs",
			owner: "attempt",
			call: "CALL frontend::compile_file_with_loader",
			needs: "shared bounded module loader with replay on pre-effect refusal",
		},
		Entry {
			name: "project-run",
			route: Fallback,
			file: "tools/project/src/workflow.rs",
			owner: "launch",
			call: "CALL assembly::command_checked",
			needs: "launch options forwarded to the artifact without entering its cache identity",
		},
		Entry {
			name: "generated-project-assembly",
			route: Fallback,
			file: "tools/project/src/generate.rs",
			owner: "wrapper",
			call: "CALL wrapper_style",
			needs: "actual generated wrapper and artifact routes are exercised by dual-path CLI acceptance",
		},
		Entry {
			name: "one-shot-eval",
			route: Fallback,
			file: "src/lib.rs",
			owner: "serve",
			call: "METHOD eval_one_shot",
			needs: "fresh interpreted slices; async and unsupported forms select legacy before effects, as does explicit --engine=legacy; no runtime retry",
		},
		Entry {
			name: "config",
			route: Direct,
			file: "src/config.rs",
			owner: "evaluate",
			call: "CALL execution::evaluate",
			needs: "with_config(false), settings schema; a refused form is a warning and the default settings",
		},
		Entry {
			name: "persistent-session",
			route: Fallback,
			file: "src/session/interactive.rs",
			owner: "eval_rendered",
			call: "METHOD eval_rendered",
			needs: "sticky --engine=execution opt-in; default is legacy; no runtime fallback; direct script and host awaits supported, futures as values deferred; dependency restarts preserve the selected engine",
		},
		Entry {
			name: "worker-jupyter",
			route: Fallback,
			file: "src/worker.rs",
			owner: "run",
			call: "METHOD eval_worker",
			needs: "sticky execution opt-in; default legacy; domain HTML/native presenters and direct script/host awaits supported; futures as values deferred",
		},
		Entry {
			name: "dep-in-session",
			route: Fallback,
			file: "src/repl.rs",
			owner: "run",
			call: "CALL crate::dep_transition::prepare",
			needs: "rebuild then replace with empty session on the same selected engine; no live context replacement",
		},
		Entry {
			name: "plot-file-run",
			route: Fallback,
			file: "adapters/plot/src/main.rs",
			owner: "main",
			call: "CALL rnx::main_with",
			needs: "text and SVG tree inputs, certified PNG bytes, opaque picture calls select legacy",
		},
		Entry {
			name: "polars-file-run",
			route: Fallback,
			file: "adapters/polars/src/main.rs",
			owner: "main",
			call: "CALL rnx::main_with",
			needs: "uncertified/opaque adapter calls select legacy",
		},
		Entry {
			name: "candle-file-run",
			route: Fallback,
			file: "adapters/candle/src/main.rs",
			owner: "main",
			call: "CALL rnx::main_with",
			needs: "uncertified/opaque adapter calls select legacy",
		},
		Entry {
			name: "postgres-file-run",
			route: Fallback,
			file: "adapters/postgres/src/main.rs",
			owner: "main",
			call: "CALL rnx::main_with",
			needs: "query futures select legacy",
		},
		Entry {
			name: "server-invocation",
			route: Blocked,
			file: "src/server.rs",
			owner: "prepare_with",
			call: "METHOD runtime",
			needs: "Value/root boundary, polling and compile/runtime handler pairing",
		},
		Entry {
			name: "server-slot",
			route: Blocked,
			file: "src/server.rs",
			owner: "slot",
			call: "METHOD runtime",
			needs: "per-slot handlers, native state, lifecycle generation and async retirement",
		},
		Entry {
			name: "http-serve",
			route: Blocked,
			file: "src/http_server/worker.rs",
			owner: "invoke",
			call: "METHOD rune",
			needs: "Bytes envelope, route metadata, polling/cancellation and slot lifetime",
		},
		Entry {
			name: "http-postgres",
			route: Blocked,
			file: "servers/http-postgres/src/main.rs",
			owner: "worker",
			call: "METHOD prepare",
			needs: "Bytes envelope, leased callbacks and database future",
		},
		Entry {
			name: "selfcheck",
			route: Blocked,
			file: "src/lib.rs",
			owner: "serve",
			call: "CALL session::checks",
			needs: "retained legacy Unit/function identity",
		},
		Entry {
			name: "fixed-startup-probe",
			route: Direct,
			file: "src/lib.rs",
			owner: "serve",
			call: "CALL engine::startup",
			needs: "typed compile/prepare/invoke scalar witness",
		},
	]
}

fn policy_rows(root: &Path) -> Result<Json> {
	let source = syntax::inventory(root)?;
	let mut rows = Vec::new();
	let mut counts = BTreeMap::new();
	let mut missing = Vec::new();
	for e in entries() {
		assert!(!e.needs.is_empty());
		if !source
			.iter()
			.any(|site| site.file == e.file && site.owner == e.owner && site.tokens == e.call)
		{
			missing.push(format!("{} {}::{} {}", e.name, e.file, e.owner, e.call));
		}
		let verdict = match e.route {
			Route::Direct => "route-to-new",
			Route::Fallback => "route-with-fallback",
			Route::Blocked => "blocked",
		};
		*counts.entry(verdict).or_insert(0usize) += 1;
		rows.push(json!({"path":e.name,"verdict":verdict,"source_file":e.file,"source_owner":e.owner,"requires":e.needs,"current_route":if matches!(e.route,Route::Blocked){"legacy"}else{"execution with pre-effect selection"}}));
	}
	for (file, owner, call) in [
		(
			"src/column/prepare.rs",
			"compile",
			"METHOD validate_entrypoint",
		),
		(
			"src/server.rs",
			"http_function",
			"METHOD validate_entrypoint",
		),
		("src/runner.rs", "run_loaded", "METHOD record_module_reads"),
		("src/runner.rs", "run_loaded", "METHOD replay_module_reads"),
		("src/runner/execution.rs", "attempt", "CALL checked::run"),
		("src/runner/execution/checked.rs", "run", "METHOD drive"),
		("src/runner/execution.rs", "invoke", "METHOD prepare"),
		("src/runner/execution.rs", "invoke", "METHOD invoke"),
		(
			"src/runner/execution/awaiting.rs",
			"drive",
			"METHOD start_sliced",
		),
		(
			"src/config/execution.rs",
			"evaluate",
			"CALL frontend::compile",
		),
		("src/config/execution.rs", "evaluate", "METHOD prepare"),
		("src/config/execution.rs", "evaluate", "METHOD invoke"),
		("src/engine.rs", "startup", "METHOD prepare"),
		("src/engine.rs", "startup", "METHOD invoke"),
		(
			"tools/project/src/workflow/git_sources.rs",
			"git_launch",
			"CALL assembly::command_checked",
		),
		(
			"src/http_server/value.rs",
			"rune",
			"CALL rune::runtime::Bytes::from_slice",
		),
		("src/server.rs", "execute", "METHOD resume"),
		("src/server.rs", "prepare_with", "METHOD runtime"),
		("src/server.rs", "slot", "METHOD runtime"),
	] {
		if !source
			.iter()
			.any(|site| site.file == file && site.owner == owner && site.tokens == call)
		{
			missing.push(format!("{file}::{owner} {call}"));
		}
	}

	assert!(
		missing.is_empty(),
		"routing wiring mismatches: {missing:#?}"
	);

	// New interpreter construction sites must be assigned an entry policy;
	// adding a file or alias cannot silently inherit a one-shot verdict.
	let constructors = syntax::vm_constructors(root)?;
	let allowed: BTreeSet<_> = [
		("src/column/scalar.rs", "new"),
		("src/lib.rs", "call"),
		("src/runner.rs", "legacy_file"),
		("src/server.rs", "execute"),
		("src/session.rs", "execute"),
	]
	.into_iter()
	.collect();
	for site in &constructors {
		assert!(
			allowed.contains(&(site.file.as_str(), site.owner.as_str())),
			"unclassified VM constructor: {}::{}",
			site.file,
			site.owner
		);
	}
	for &(file, owner) in &allowed {
		assert!(
			constructors
				.iter()
				.any(|s| s.file == file && s.owner == owner),
			"missing VM boundary {file}::{owner}"
		);
	}
	Ok(
		json!({"rows":rows,"counts":counts,"vm_boundaries":constructors,"test_file_oracles":syntax::file_oracles(root)?,"observations":"live routing policy; API invariants belong to Rune, per-path runtime evidence belongs to CLI comparisons"}),
	)
}

fn session_blocker() -> Result<Json> {
	let (c, life, _) = context()?;
	let mut legacy = crate::session::Session::new(c)?;
	let inputs = [
		"let n=7;let c=||n;let shared=[1];0",
		"shared.push(2);c()",
		"shared.len()",
	];
	let mut generated = Vec::new();
	let mut values = Vec::new();
	for input in inputs {
		let value = legacy.eval(input)?;
		values.push(value.as_integer::<i64>()?);
		generated.push(legacy.last_generated().to_owned());
	}
	assert_eq!(values, [0, 7, 2]);
	legacy.close()?;
	life.close()?;
	let (context, life, _) = context()?;
	let mut session = crate::session::domain_session::DomainSession::new(
		context,
		crate::session::DEFAULT_CEILING,
	)?;
	let mut execution_rows = Vec::new();
	for (i, input) in inputs.iter().enumerate() {
		let returned = session
			.eval_rendered(input, &crate::format::Limits::default())?
			.ok_or("missing session result")?;
		assert_eq!(returned, values[i].to_string());
		execution_rows.push(json!({"returned":values[i]}));
	}
	session.close()?;
	life.close()?;
	Ok(
		json!({"inputs":inputs,"generated_sources":generated,"legacy":values,"execution":execution_rows,"verdict":"opt-in synchronous REPL session; default and notebook remain legacy"}),
	)
}

fn synchronous_and_byte_boundaries() -> Result<Json> {
	// Exhaustive: a new Root representation requires an explicit inventory decision.
	fn represented(t: Type) -> &'static str {
		match t {
			Type::Unit
			| Type::Bool
			| Type::I64
			| Type::U64
			| Type::F64
			| Type::Char
			| Type::Ordering => "scalar",
			Type::String
			| Type::Vec
			| Type::Tuple
			| Type::Object
			| Type::Option
			| Type::Result
			| Type::GeneratorState
			| Type::ControlFlow => "builtin payload",
			Type::Struct(_) => "script nominal",
			Type::Host(_) => "enrolled opaque value in a checked execution session",
			Type::Range
			| Type::RangeFrom
			| Type::RangeFull
			| Type::RangeInclusive
			| Type::RangeToInclusive
			| Type::RangeTo => "range",
			Type::Iterator => "builtin iterator",
			Type::Function => "same-program function",
			Type::Bytes => "shared byte string in the execution store",
			Type::VecIter
			| Type::ObjectIter
			| Type::ObjectKeys
			| Type::ObjectValues
			| Type::OptionIter
			| Type::RangeIter
			| Type::UnsignedRangeIter
			| Type::CharRangeIter
			| Type::RangeFromIter
			| Type::UnsignedRangeFromIter
			| Type::CharRangeFromIter
			| Type::RangeInclusiveIter
			| Type::UnsignedRangeInclusiveIter
			| Type::CharRangeInclusiveIter
			| Type::StringSplit
			| Type::CharSplit
			| Type::FunctionSplit
			| Type::Chars
			| Type::Skip
			| Type::Take
			| Type::Map
			| Type::Filter
			| Type::FilterMap
			| Type::FlatMap
			| Type::Enumerate
			| Type::Chain
			| Type::Rev
			| Type::Peekable
			| Type::Once
			| Type::Empty
			| Type::HashMapIter
			| Type::HashMapKeys
			| Type::HashMapValues
			| Type::HashSetIter
			| Type::Difference
			| Type::Intersection
			| Type::Union
			| Type::VecDequeIter
			| Type::GeneratorIter => "iterator type value",
			Type::Array => "Array",
			Type::ArrayIter => "ArrayIter",
			Type::Snapshot => "Snapshot",
			Type::HashMap => "HashMap",
			Type::HashSet => "HashSet",
			Type::VecDeque => "VecDeque",
			Type::Generator => "generator",
			Type::Future => "call that an await runs",
			Type::Stream => "stream",
		}
	}
	assert_eq!(represented(Type::Function), "same-program function");
	// Rune owns the exhaustive public-API invariant. rnx asserts the exact
	// types it consumes, without parsing source from a different repository.
	let _: fn(&mut Executor) = Executor::request_cancel;
	type PrepareEntry = for<'a> fn(
		&'a mut Executor,
		&'a frontend::Program,
		&'a mut Store,
		u32,
		&'a [&'a rune::execution::value::Root],
	) -> std::result::Result<
		rune::execution::execute::PreparedInvocation<'a>,
		rune::execution::execute::PrepareError,
	>;
	let _: PrepareEntry = Executor::prepare;
	Ok(
		json!({"Bytes":"shared byte strings outside sessions","host_values":"session Store owns runtime::Value, the legacy Any object; replace its native ownership/borrow and host-handler ABI before removing the legacy runtime","executor_api":"synchronous complete invoke and exclusive resumable sliced invocation; async remains legacy"}),
	)
}

/// Runs inside the bound dev executable before its cross-suite completes.
pub(crate) fn run(root: &Path, rune_root: &Path) -> Result<Json> {
	syntax::self_check();
	weights::self_check();
	Ok(
		json!({"host_shapes":host_inventory(root)?,"entry_paths":policy_rows(root)?,"session":session_blocker()?,"driver_and_bytes":synchronous_and_byte_boundaries()?,"source_weights":weights::run(root,rune_root)?}),
	)
}
#[test]
fn registered_host_shapes_and_source_entry_paths_match_policy() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	host_inventory(root).unwrap();
	policy_rows(root).unwrap();
}
#[test]
fn host_refusal_reasons_match_registration_policy() {
	for policy in host_policy() {
		let reason = crate::session::domain_session::host_wait_reason(policy.path);
		if policy.producer {
			assert_ne!(
				reason, "host enrollment",
				"missing specific refusal reason: {}",
				policy.path
			);
			continue;
		}
		match policy.class {
			Class::Typed
			| Class::DynamicOutput
			| Class::StringInput
			| Class::TreeInput
			| Class::Awaited => {
				assert_eq!(
					reason, "host enrollment",
					"enrolled function still has a refusal reason: {}",
					policy.path
				)
			}
			Class::HostValue => {} // Native receivers are outside the stock free-function table.
		}
	}
}

#[test]
fn retained_function_crosses_programs_in_opt_in_session() {
	session_blocker().unwrap();
}

#[test]
#[ignore = "requires RNX_VERIFY_RUNE_ROOT; cross --suite all runs this inventory"]
fn complete_inventory_of_bound_sources() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	let rune = std::env::var_os("RNX_VERIFY_RUNE_ROOT").expect("explicit Rune source checkout");
	let report = run(root, Path::new(&rune)).unwrap();
	if let Some(out) = std::env::var_os("RNX_R1B_OUT") {
		std::fs::write(out, serde_json::to_vec_pretty(&report).unwrap()).unwrap();
	}
}

/// ADR0246 consumes the tested registration list, not a second inventory.
pub(crate) fn session_parity_hosts(remove: bool) -> Result<Json> {
	let mut rows = Vec::new();
	for p in host_policy() {
		if p.class == Class::HostValue {
			rows.push(crate::session::parity::observe_host_value(p.path)?);
			continue;
		}
		if p.class == Class::Awaited {
			rows.extend(crate::session::parity::awaiting::host(
				p.path, p.args, p.producer,
			)?);
			continue;
		}
		let input = format!("{}({})", p.path, p.args);
		let source = format!("pub fn main(){{{input}}}");
		let (c, life, _) = context_with_parity_fault(remove && p.path == "text::group_digits")?;
		let mut legacy_sources = sources(&source);
		let legacy = rune::prepare(&mut legacy_sources).with_context(&c).build();
		if let Err(e) = legacy {
			rows.push(json!({"function":p.path,"input":input,"class":"Not classified","reason":"legacy-witness","detail":e.to_string()}));
			life.close()?;
			continue;
		}
		let observed = if p.producer {
			let mut domain = rune::execution::domain::ProgramDomain::new(
				Default::default(),
				Default::default(),
				c.execution_runtime()?,
			)
			.map_err(|e| format!("{e:?}"))?;
			let input = format!("pub fn main(s){{let r={input};(#{{}},r)}}");
			let result = domain
				.compile_session(
					&c,
					&mut sources(&input),
					&mut Diagnostics::new(),
					1,
					&[],
					&[],
				)
				.map(|_| ());
			assert_eq!(
				result.as_ref().err().and_then(|e| e.refusal),
				Some(Refusal::Native)
			);
			result
		} else {
			compile(&c, &source).map(|_| ())
		};
		match observed {
			Err(e) if e.refusal.is_some() => {
				rows.push(json!({"function":p.path,"input":input,"class":"Refused for a host function","reason":crate::session::domain_session::host_wait_reason(p.path),"construct":p.path,"input_shape":p.input,"work_group":crate::session::domain_session::host_wait_reason(p.path)}));
			}
			Err(e) => {
				rows.push(json!({"function":p.path,"input":input,"class":"Domain-only failure","reason":format!("{e:?}")}));
			}
			Ok(_) => {
				if crate::session::host_enrollment::needs_isolated_witness(p.path) {
					rows.push(crate::session::host_enrollment::isolated_witness(p.path)?);
					life.close()?;
					continue;
				}
				if crate::clock_properties::Property::for_function(p.path).is_some() {
					rows.push(crate::session::parity::clocks::observe(p.path, c)?);
					life.close()?;
					continue;
				}
				let safe = p.path.starts_with("std::csv::")
					|| p.path.starts_with("path::")
					|| p.path.starts_with("text::")
					|| matches!(
						p.path,
						"json::parse"
							| "web::decode_component"
							| "time::parse"
							| "time::format"
							| "time::rfc3339"
							| "io::eprint"
					);
				if safe {
					rows.push(crate::session::parity::observe_host(p.path, &input, c)?);
				} else {
					rows.push(json!({"function":p.path,"input":input,"class":"Admitted, not executed","reason":if p.path=="io::stdin" {"stdin"} else if p.path.starts_with("time::") {"clock"} else {"filesystem"}}));
				}
			}
		}
		life.close()?;
		if rows.last().is_some_and(|r| {
			matches!(
				r["class"].as_str(),
				Some("Different result" | "Domain-only failure" | "Unreviewed wording")
			)
		}) {
			break;
		}
	}
	Ok(json!(rows))
}
/// Same installed core modules for the independent session side.
pub(crate) fn session_parity_context() -> Result<Context> {
	let (context, _, _) = context()?;
	Ok(context)
}
