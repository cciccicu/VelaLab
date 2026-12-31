# 核对公开全量 OTA

本轮使用这些脚本核对的全量包、未找到全量的版本及实际运行结果见[完整 OTA 覆盖表](../../docs/FIRMWARE_COVERAGE.md)。

供维护者在仓库根目录运行。需要 Python 3.11+、Git 和 curl。首次运行用独立空目录存放公开元数据。若旧目录只有镜像的 JSON 索引，先用 `--refresh` 补齐发布标签与附件页，再做离线查询。省略 `--refresh` 时全程离线。刷新时先在临时目录收齐并核对所有来源和指定的本地缓存，成功后逐个替换同名文件。下载或校验失败会保留上次的离线清单。替换不保证跨文件原子性，刷新和读取请错开。安装、下载 OTA 和镜像制备仍由 VelaLab 处理。

```sh
python3 -B scripts/firmware/test_audit.py
python3 -B scripts/firmware/audit.py .local/ota-index --refresh > .local/releases.json
python3 -B scripts/firmware/audit.py .local/ota-index --cache "$VELALAB_HOME/cache/firmware" > .local/checked.json
```

- 分别枚举 [MiWearFirmwareArchives](https://github.com/AstralSightStudios/MiWearFirmwareArchives/releases) 和[镜像发布页](https://github.com/hrk666666/firmware-archives-public/releases)的标签，逐个读取 GitHub 的附件列表。仅采纳全量命名、标签相符且同一附件包含完整 SHA-256 的记录。源码包、增量包和只有标签的版本不计入全量。GitHub 调整附件页面结构时需复核解析。
- 补查 [XiaomiFirmwareUpdater](https://github.com/XiaomiFirmwareUpdaterReleases/wearables_firmware/releases) 的穿戴设备 OTA 和 [MiWatchesFirmwareArchive](https://github.com/Aser-Mohamed/MiWatchesFirmwareArchive/releases) 的国际版。前者按产品名与文件名匹配，后者用明确的产品映射。这些是待导入候选，仍要验证格式与内容。
- 按一次查询得到的 [镜像](https://github.com/hrk666666/firmware-archives-public) 提交读取 `docs/data.json`。对同一附件，发布页提供完整摘要，索引补充大小。相同链接只列一次，两处信息都须核对。只有在所有发布页均未找到、仅有索引且本地没有同名文件时，才保留 `sha256_prefix`，不能按前缀合并。网络错误、同名摘要冲突以及本地同名文件与已知摘要或大小不符均报错。
- 输出为 JSON 数组。范围包含 n 至 r 代、代号 62 至 67 的小米与米家穿戴产品，包括同号的其他硬件。每条保留产品、版本、文件名、来源。选填本地缓存路径会按内容计算完整 SHA-256，`local` 列出具有相同摘要的本地文件，`bytes` 为可核实的字节数。不跟随缓存中的符号链接。不同地区、联名版或 NFC 版可能共用相同文件，勿仅凭相同摘要注册机型。
- 不自动改动预设。逐项确认 QEMU 板型、OTA 结构、AP 产品和版本、分区边界后才可制备测试实例。另按 [Guest Tools 移植说明](../../emulator/guest/README.md)校验原始 AP、服务和 ABI，再用 [guest_matrix](../../emulator/examples/guest_matrix.rs)验证实际运行状态。归档存在、缓存命中、AP 相同和成功运行分别记录。

## 追查只有增量线索的版本

```sh
python3 -B scripts/firmware/gaps.py .local/ota-index > .local/gaps.json
python3 -B -m unittest discover -s scripts/firmware
```

离线重读同一批元数据，沿用已记录的标签，忽略过期页面。增量线索同时来自两个归档的附件列表和镜像索引，发布页新增而索引尚未收录的文件也参与核对。按产品和版本从增量包的起点（`from`）和终点（`to`）分别扣除四个来源能找到的同名全量。两个列表独立去重。没有下载或应用增量，这些线索不进入全量计数、预设或通过数。

即使标签列表不变，也应定期用 `--refresh` 重新核对附件。例如 [手环 11 TC 的 4.100.215](../../docs/DEVICES.md#手环-11-大陆版本共包) 起初仅在增量终点出现，随后在原标签下找到了同名全量。共包需要另外核实发布关系、全量和 AP 摘要、原厂产品表以及该板的实际表现。不要从相同版本号推断可用。

### 查历史索引中的全量线索

可选。使用本地已有的完整 Git 历史，或先单独取得公开索引仓库。下面第二条命令只读本地，不会拉取缺失的对象。版本固定为同一轮 `audit.py` 留下的 `mirror.ref`，不会随工作区或分支头变化。

```sh
git clone --no-checkout --no-tags https://github.com/hrk666666/firmware-archives-public.git .local/ota-mirror
python3 -B scripts/firmware/gaps.py .local/ota-index --mirror-history .local/ota-mirror > .local/gaps.json
```

脚本拒绝浅克隆和与 `mirror.json` 不一致的记录。沿合并历史核对每次新增或修改的 `docs/data.json`，按产品、版本、文件名、摘要前缀和字节数一起比较。同文件换地址不重复计数。输出中的 `history.unlisted` 给出当前镜像索引未列出的历史文件和可复查的修订。记录不证明附件仍能下载，也不能仅凭短摘要认定它与某个全量相同。它们不参与 `from`、`to` 缺口扣减或交互通过率计算。

## 对比可选组合和实测结果

同一次构建使用相同的 cfg。下面的命令导出实验板型和公开预设，运行原厂实例需要先按[构建说明](../../docs/BUILD.md)准备匹配的 QEMU、宿主和 Guest Tools。只核对公开预设时去掉 `RUSTFLAGS`，只查目录时省略运行示例与最后的结果文件。

```sh
python3 -B scripts/firmware/test_report.py
RUSTFLAGS="--cfg velalab_device_lab" cargo test --locked -p velalab-emulator --lib \
  export_ota_selections -- --ignored --nocapture > .local/catalog.txt
RUSTFLAGS="--cfg velalab_device_lab" cargo run --locked -p velalab-emulator \
  --example guest_matrix -- --interact --rpk "$RPK" n66@3.1.32 > .local/n66.ndjson
python3 -B scripts/firmware/report.py .local/checked.json .local/catalog.txt \
  .local/n66.ndjson > .local/coverage.json
python3 -B scripts/firmware/test_table.py
python3 -B scripts/firmware/table.py .local/coverage.json --gaps .local/gaps.json > .local/boards.md
```

- `packages` 只合并完整包 SHA-256 相同的记录。`selected_by` 是选择这份包的板型与版本。`unresolved` 保留只有短摘要的文件。比如 p67tc 3.101.028 与 p67cn 的 AP 相同而两个完整包不同，仍会分别列出。
- `unselected_products` 按“产品名@版本”列出未登记该完整包的发布地址。对同一产品和版本的不同完整包分别核对。例如 o66gl、o66gln、o66glp、o66glt 在公开归档中共用 3.2.7，前两个的实测不会覆盖后两个。登记产品名取自机型，不用预设短名猜测。
- `targets` 按编译后的机型目录列组合、公开状态、OTA 与 AP 摘要。`published_as` 是同一包、同一版本的源产品名。不同产品可以选同一已核实包，不能据此推断有其他板型。`cached` 仅反映此次传给 audit.py 的缓存中能否找到同摘要文件。
- `runs` 要求板型、版本和所选固件 URL 与同一构建的导出一致。目录按完整摘要核对下载内容，示例只记录所选 URL，报告本身不会复查当时的实例。多次观察各自保留结果文件、行号、通过项和错误项。应用列表为空也可以表示查询成功，安装、启动、交互和退出分别核实。未执行某一步不会推断通过。所选 URL 变化、早期制备失败或缺少 URL 的旧运行可能落入 `unmatched_runs`，需要另查原始记录。
- `system` 要求同一次开机完成开发初始化、Guest 应答、文件往返、NSH、控件树、伴侣连接、表盘列表、切换并恢复、结束前的 Guest 应答、停机共 10 项。还要有设备截图、设置发布、表盘 ID 往返、首尾应答和诊断证据。设备侧任何错误或未知伴侣错误均不能通过。单列的应用错误、伴侣报告的应用列表或应用交互错误保留在 `errors` 中，只影响完整交互。
- 表格按板型和版本统计。完整交互通过和仅系统项通过互斥。后者表示至少有一次完整的系统验证，无法据此判定缺少的应用能力是固件限制、测试未执行还是测试中断。应结合原始错误和逐版说明。不同组合之间、不同开机之间不拼接结果。
- `interactive` 只在同一次运行完成初始化、Guest 握手、32785 字节文件往返、NSH、控件树、伴侣连接、表盘列表与切换恢复、应用清单、PulsePad 安装启动与交互、重启换 PID、停止卸载、最后握手复核和设备停机，且没有错误记录时为真。仅统计 `targets` 内的运行。只读、未配对或无快应用服务的固件应分别查看 `passed` 与 `errors`。
- 同一实例和运行会话只计一次。若两个输入重用了同一对标识，脚本报告两处文件和行号并中止。重新开机有独立会话，同名实例可另计。缺少标识的中断记录仍能展示部分进展。
- 对系统项齐全的记录，另外核对同一次开机的 Guest 服务起点及递增的请求数和时间、设备截图以及 30 秒亮屏设置的运行值和发布值。初次 Guest 回显必须与 NSH 的随机数相同，末次为相同 32 位值逐位取反。还要有停机前的运行会话、运行中 QMP、无异常串口和复位的诊断记录。遗漏或矛盾记为 `evidence.*`，保留单项结果，不计完整通过。
- 系统检查还要有不同的原表盘和目标表盘、切换后和还原后的当前表盘 ID。完整交互另需应用截图和活动层应用树。核对 PulsePad 包名和仍在运行的原 PID，再核对按 3 后计数为 1、统计页显示本次输入 3 的文本。缺少这些证据时，即使原记录中的完成标记都为真也不计完整通过。
- 单次记录的 `boot_ms`、`nodes`、`face_count`、`pid` 和 `restart_pid` 可直接用于逐版结果表。缺失值或无效计数显示为 `null`。共用同一完整包摘要的目录项必须指向相同的 AP 摘要和字节数，即使来自不同网址。
- 按完整 SHA-256 计算各范围的不同完整包数。公开和实验构建可能共享同一个包，合计时重新去重。有记录的组合只要有一次独立完整通过便算完整通过，分表仍列出全部匹配次数。未测与有记录但未通过分列。
- `source_listed` 单独核对预设所选 URL、完整摘要和版本在本次源清单中能否同时匹配。内容相同、地址不同只证明存在共包或镜像。若指定地址已经指向不同内容，脚本报错。地址未在清单中出现时保留匹配的内容证据并标注地址未匹配。这个离线检查不请求下载地址。
- 表格自动列出有完整摘要但没有登记相同产品、版本和包的记录，并标出共用该包的已登记组合数。仅有短摘要的文件单列数量，不能根据版本或同一包的其他板型推断硬件支持、下载成功或实际交互。
- 可选的 `--gaps` 接受同一批元数据生成的增量线索。按产品名和版本同时匹配登记信息。即使目录有共包，能否实际使用仍需查该板型的运行记录。
- `table.py` 只生成 Markdown 表格，分开普通和实验构建。每行各列来自一次运行。优先选择完整交互通过的记录，其次是系统项全过的记录，再比较已通过项目数和错误数，仍相同则保留输入靠前的记录。分母是匹配到的运行数。不同构建或诊断参数的结果请分别输入，未匹配的运行记录保留在 JSON。生成结果不包含本地运行文件名和诊断正文。

## 离线核对本地完整包与原厂产品表

先在独立的 `VELALAB_HOME/cache/firmware` 备齐这次构建所选的完整包。实验板型使用下面的命令。只核对公开预设时去掉 `RUSTFLAGS`。

```sh
RUSTFLAGS="--cfg velalab_device_lab" cargo test --locked -p velalab-emulator --lib \
  cached_ap_products -- --ignored --nocapture
```

按文件名遍历缓存目录中的预设文件。测试持有共享锁，校验完整包长度和 SHA-256，沿用制备实例的容器解析与 AP 版本、产品名、芯片和布局检查，再与 Guest Tools 指定的 AP 摘要核对。同一文件只解一次 AP，所有选择该文件的板型都要通过检查。同内容的不同文件名分别检查，因此文件数可能多于不同完整包的数量。测试不下载、不创建实例，也不改变文件归属。

若原厂启动卷含 `miwear_product.json`，同一条记录必须同时命中完整产品名、铭牌型号和预设指定的板号。板号可为一个数字或一组数字。依赖引脚选型而未指定工厂板号的设备只核对前两项，具体引脚效果需要开机验证。缺少产品表时输出 `no product table`，仍须通过前述检查。这项测试不验证外设接线、运行中的产品选择或原厂服务。
