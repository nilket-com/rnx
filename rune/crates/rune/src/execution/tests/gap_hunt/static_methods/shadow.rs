// Live differential over every method name a new fast path recognizes: a
// program that defines a script method of that name either refuses or matches
// stock. It reads no frozen observation.

/// Names the lowering dispatches on without a script target: from each table,
/// and every method that the library registers.
fn fast_path_names() -> Vec<String> {
	use crate::compile::meta::{AssociatedKind, Kind};

	let mut names = vec![
		"len",
		"clone",
		"push",
		"collect",
		"sort_by",
		"get",
		"contains_key",
		"insert",
		"remove",
		"is_empty",
		"abs",
		"round",
		"powf",
		"cmp",
		"unwrap",
		"expect",
		"is_some",
		"is_none",
		"is_ok",
		"is_err",
		"unwrap_or",
		"chars",
		"skip",
		"take",
		"count",
		"next",
		"sum",
		"product",
		"map",
		"filter",
		"filter_map",
		"flat_map",
		"enumerate",
		"chain",
		"rev",
		"fold",
		"reduce",
		"find",
		"any",
		"all",
		"iter",
	];
	names.extend(crate::function::text::Method::ALL.iter().map(|m| m.name()));
	names.extend(
		crate::function::number::Method::ALL
			.iter()
			.map(|m| m.name()),
	);
	names.extend(crate::function::iter::Name::ALL.iter().map(|n| n.as_str()));
	let mut names: Vec<_> = names.into_iter().map(String::from).collect();
	let context = Context::with_default_modules().unwrap();
	names.extend(
		context
			.file_inventory_metas()
			.iter()
			.filter_map(|meta| match &meta.kind {
				Kind::Function {
					associated: Some(AssociatedKind::Instance(name)),
					..
				} => Some(name.to_string()),
				_ => None,
			}),
	);
	names.sort_unstable();
	names.dedup();
	names
}

/// One engine's outcome, reduced to what both engines must agree on.
fn legacy_shadow(program: &str, context: &Context) -> Json {
	let mut sources = Sources::new();
	sources
		.insert(Source::new("shadow.rn", program).unwrap())
		.unwrap();
	let mut diagnostics = Diagnostics::new();
	let mut vm = crate::prepare(&mut sources)
		.with_context(context)
		.with_diagnostics(&mut diagnostics)
		.build_vm()
		.unwrap();
	match crate::runtime::budget::with(200_000, || vm.call(["main"], ())).call() {
		Ok(value) => json!({"value":runtime_graph(&value)}),
		Err(e) => json!({"error":error(&e, &sources)["class"]}),
	}
}

fn shadow(program: &str, context: &Context) -> Option<Json> {
	let mut sources = Sources::new();
	sources
		.insert(Source::new("shadow.rn", program).unwrap())
		.unwrap();
	let built = frontend::compile(&mut sources, context, &mut Diagnostics::new(), 16).ok()?;
	let mut store = Store::new(Limits {
		entries: 4096,
		bytes: 4 << 20,
	})
	.unwrap();
	let mut executor = Executor::new().unwrap();
	executor
		.set_host_runtime(Some(context.execution_runtime().unwrap()))
		.unwrap();
	let main = built.function(Hash::type_hash(["main"])).unwrap();
	Some(
		match executor.invoke(&built, &mut store, main, &[], 200_000) {
			Ok(root) => {
				let value = store.import(&root).unwrap();
				let runtime_graph = graph(&mut store, value);
				store.root_release(root).unwrap();
				json!({"value":runtime_graph})
			}
			Err(failure) => json!({"error":self::failure(&failure, &built, &sources)["class"]}),
		},
	)
}

fn shadow_contract(part: &str) {
	const ARGS: [(&str, &str); 7] = [
		("", ""),
		("a", "1"),
		("a", "|x|x"),
		("a", "|x,y|x"),
		("a,b", "1,2"),
		("a,b", "1,|x|x"),
		("a,b", "|x|x,|x,y|x"),
	];
	let listing: Json = serde_json::from_str(include_str!(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../../tools/xtask/manifests/shadow.json"
	)))
	.unwrap();
	let parts = listing["parts"].as_object().unwrap();
	let mut listed_names: Vec<_> = parts
		.values()
		.flat_map(|names| names.as_array().unwrap())
		.map(|name| name.as_str().unwrap())
		.collect();
	listed_names.sort_unstable();
	assert_eq!(listed_names, fast_path_names(), "shadow coverage differs");
	assert_eq!(listing["args"], ARGS.len());

	let context = Context::with_default_modules().unwrap();
	let mut outcomes = Vec::new();
	let mut row_differences = super::ContractRows::default();
	for name in parts[part].as_array().unwrap() {
		let name = name.as_str().unwrap();
		for (arg_index, (params, args)) in ARGS.into_iter().enumerate() {
			let params = if params.is_empty() {
				String::from("self")
			} else {
				format!("self,{params}")
			};
			let named = format!("struct H{{h}}impl H{{fn {name}({params}){{\"script\"}}}}");
			let tuple = format!("struct H(h);impl H{{fn {name}({params}){{\"script\"}}}}");
			let call = format!("{name}({args})");
			let programs = [
				format!("{named}pub fn main(){{H{{h:1}}.{call}}}"),
				format!("{tuple}pub fn main(){{let x=H(1);x.{call}}}"),
				format!("{named}fn f(x){{x.{call}}}pub fn main(){{f(H{{h:1}})}}"),
				format!("{named}fn f(x){{x.{call};7}}pub fn main(){{f(H{{h:1}})}}"),
				format!("{named}fn f(x){{x.{call}}}pub fn main(){{f([3,1,2])}}"),
				format!("{named}pub fn main(){{\"abc\".{call}}}"),
				format!(
					"{named}fn f(x){{let s=0;for i in 0..x.{call}{{s+=1;}}s}}pub fn main(){{f(H{{h:1}})}}"
				),
				format!("{named}pub fn main(){{H{{h:1}}.{call}.count()}}"),
				format!("{named}pub fn main(){{H{{h:1}}.{call}.map(|v|v).collect::<Vec>()}}"),
				format!("{named}pub fn main(){{H{{h:1}}.{call}.contains(3)}}"),
			];
			assert_eq!(listing["forms"], programs.len());
			for (form_index, program) in programs.into_iter().enumerate() {
				let id = format!("{name}/{arg_index}/{form_index}");
				let execution = shadow(&program, &context);
				outcomes.push((id, execution.is_some()));
				if let Some(execution) = execution {
					row_differences.check(&program, |_diagnostic| {
						assert_eq!(execution, legacy_shadow(&program, &context), "{program}");
					});
				}
			}
		}
	}
	row_differences.finish();
	// Start on a new line after the test harness's selector.
	println!("\nRNX_SHADOW_PART {}", json!(outcomes));
}

macro_rules! shadow_parts {
	($($test:ident: $part:literal),+ $(,)?) => {
		$(
			#[test]
			#[ignore = "C18a live shadow differential; run by the native gates"]
			fn $test() {
				shadow_contract($part);
			}
		)+
	};
}

shadow_parts!(
	shadow_contract_0: "shadow-0",
	shadow_contract_1: "shadow-1",
	shadow_contract_2: "shadow-2",
	shadow_contract_3: "shadow-3",
	shadow_contract_4: "shadow-4",
	shadow_contract_5: "shadow-5",
	shadow_contract_6: "shadow-6",
	shadow_contract_7: "shadow-7",
);
