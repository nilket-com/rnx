# Native setup calibration on the published base

Every cell below passed. Each pair of numbers gives the guest instruction counts at fixture sizes 1 and 5. W counts product instructions and the other-object partition, including unattributed code. T counts the whole measured window, including system work. Each delta is relative to the unmodified base.

| Workload | Metric | Base setup | Allowance | Training link | Training cold | Reserve link | Reserve cold |
|---|---|---:|---:|---:|---:|---:|---:|
| fib | W | 44587841/44587841 | 222939/222939 | 0/0 | 0/0 | 0/0 | 0/0 |
| fib | T | 47876899/47876899 | 239384/239384 | 8/8 | 0/0 | 8/8 | 0/0 |
| loops | W | 4584434/4584434 | 22922/22922 | 0/0 | 0/0 | 0/0 | 0/0 |
| loops | T | 5690961/5690961 | 28454/28454 | 8/8 | 0/0 | 8/8 | 0/0 |
| numeric_calls | W | 6648457/6648457 | 33242/33242 | 0/0 | 0/0 | 0/0 | 0/0 |
| numeric_calls | T | 7938456/7938456 | 39692/39692 | 8/8 | 0/0 | 8/8 | 0/0 |
| shared_rows | W | 132372/132372 | 661/661 | 0/0 | 0/0 | 0/0 | 0/0 |
| shared_rows | T | 870530/870530 | 4352/4352 | 0/0 | 0/0 | 0/0 | 0/0 |
| awfy_sieve | W | 15149353/15149353 | 75746/75746 | 0/0 | 0/0 | 0/0 | 0/0 |
| awfy_sieve | T | 17076783/17076783 | 85383/85383 | 8/8 | 0/0 | 8/8 | 0/0 |
| awfy_permute | W | 174627372/174627372 | 873136/873136 | 0/0 | 0/0 | 0/0 | 0/0 |
| awfy_permute | T | 182880717/182880717 | 914403/914403 | 8/8 | 0/0 | 8/8 | 0/0 |
| vec_iter_i64 | W | 9162627/9162627 | 45813/45813 | 0/0 | 0/0 | 0/0 | 0/0 |
| vec_iter_i64 | T | 10799352/10799352 | 53996/53996 | 8/8 | 0/0 | 8/8 | 0/0 |
| vec_iter_bool | W | 8331065/8331065 | 41655/41655 | 0/0 | 0/0 | 0/0 | 0/0 |
| vec_iter_bool | T | 9794729/9794729 | 48973/48973 | 8/8 | 0/0 | 8/8 | 0/0 |

The installed runner helper was byte-identical across the four perturbations. The four engine images were distinct. For each pair, both inner phases had matching product functions, call counts and conditional branch outcomes. Both sizes had identical output, invocation boundaries and route. The cold routines were absent from the measured paths.

| Variant | Engine SHA-256 | Measured engine symbols with changed addresses | Score SHA-256 | Path comparison SHA-256 |
|---|---|---:|---|---|
| training-link | ae03b144c0400ffab77fd81409bf68c4b9f06be1fe8c8fa1402bbc1b0d8582d6 | 1174 | 4b184e7951f68ffa9c4332586b6179106736e645314ee2640def3e700bd550d2 | 79e7bd2eb1a61232e4c98247cd625ec11ddd5452ef72a6187dcd1fc27a31efae |
| training-cold | 0aa6700e29b22de0452acf324c1d39522b0a9bb5c103c8c0ae1b22bd35df3556 | 389 | 52b1262638955baeebcf6ae4ad3931e07185afc0c7b5a2b7248492e55e952abc | a804b51921f5ccbb08dbb48052ec29f649ed20299ab7f93f536896f360165e73 |
| reserve-link | 222b1d9a23f3aa43f6fc8a4d991c52566616fcd5faa73d7f3c171fcfde168d03 | 1174 | d3c927078996d67a710222ec7128fee0ab2a651e4cf4f6a5a62d5505321b3e82 | 79e7bd2eb1a61232e4c98247cd625ec11ddd5452ef72a6187dcd1fc27a31efae |
| reserve-cold | 5a029275d157ce1bd038ed795f1cb4cda6fb06fabe69aac9c32dc81e507f7d70 | 389 | d0f5e17746a6ddeb027e6e0d41496c7cecafcb13c6c9c65e44ca1522e2a7ecde | d3f313cc6fb7383cd882a9ce205aba3964640a92f89df0a56fa88e9304bc76e6 |

## Matched regressions

The unplanted shared_rows measurement used the same instrumented ELF as every planted run. Each profile contains one call to the helper per phase. The table shows its self-instruction delta, independently equal to the W phase delta. Each score was computed after the direct profile check.

| Case | Size | Setup delta | Execution delta | Profile proof SHA-256 |
|---|---:|---:|---:|---|
| control | 1 | 0 | 0 | 57c0d6bf9f6f6455f34608ab5b0aafa1a9b59181687aa12455e22c1299134afb |
| control | 5 | 0 | 0 | 57c0d6bf9f6f6455f34608ab5b0aafa1a9b59181687aa12455e22c1299134afb |
| fixed | 1 | 1322 | 0 | ef72552a3d50dbb52691ca15085261af89a53920e8780ada49c8724736f6cf56 |
| fixed | 5 | 1322 | 0 | ef72552a3d50dbb52691ca15085261af89a53920e8780ada49c8724736f6cf56 |
| growth | 1 | 0 | 0 | 7bb452d6ef1347486926352dcd5e35d8d1916ad414768a97895046b010f8479a |
| growth | 5 | 2 | 0 | 7bb452d6ef1347486926352dcd5e35d8d1916ad414768a97895046b010f8479a |
| execution | 1 | 0 | 0 | fd7baf690ea9bc2358c0a959f09223c967669a29ce9c62447c2d0f00954902eb |
| execution | 5 | 0 | 1380 | fd7baf690ea9bc2358c0a959f09223c967669a29ce9c62447c2d0f00954902eb |
