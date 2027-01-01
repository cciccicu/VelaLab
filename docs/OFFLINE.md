# 原厂实例关机存储

[`Device::offline()`](../emulator/src/offline.rs) 独占访问已关机实例。CLI 通过 `velalab emulator clone`、`reset` 和 `velalab device 实例 offline` 使用。Desktop 和 VS Code 关机时在文件树中展示 `/data` 卷，路径以卷根为起点。操作只修改实例存档，无需启动固件或启用 Guest Tools。

## 关机克隆

`Offline::clone_to` 以主机实例键和可选显示名创建一个新 UUID。克隆继承固件、全部机型可写镜像、外设存储、虚拟伴侣与已配对状态。虚拟工厂标识和 MAC 随完整存档保留。文件逐个写入新的独立目录，不与源共享可写文件。目标已存在、源文件缺失或复制失败时不发布副本。

不带走原实例的日志、运行锁、当前会话、派生的调试 AP 或目录中的无关文件。调试服务开关随副本保留，首次配对的自动确认授权按实例独立设置。尚未完成配对的源实例克隆后需要对副本另行授权。外部程序如按 MAC 区分设备，不能据此区分同一份存档的两个副本。

```bash
cargo test --locked -p velalab-emulator --lib offline::duplicate
cargo test --locked -p velalab-emulator --lib paired_twins -- --ignored --nocapture --test-threads=1
```

第二条命令在 `n66@3.1.32` 和 `q66@4.100.179` 上分别先完成首次配对并写入文件，关机克隆，然后同时运行两个实例，各自连接虚拟伴侣、读取表盘列表，分别覆盖同一设备路径并再次冷启动核对。

## 独占范围与验证方法

离线操作与启动、删除和改配置共用生命周期锁和镜像占用锁。停止操作只读打开已有的生命周期锁。取得锁后重新核对实例 UUID、板型、固件版本和 QEMU 进程身份。锁冲突、进程仍在运行、同名实例已重建或运行记录损坏都会中止。整个读取、修改和发布过程持锁。操作结束时释放锁，调用方再决定何时开机。

单镜像编辑先复制到同一目录下的临时文件。只向副本写入，检查容量未改变并同步数据后才替换原文件。复制镜像时跳过完整的零区间。Linux 宿主还会在读到全零缓冲区后通过 `SEEK_DATA` 跳过长空洞，不支持时继续按块复制。Windows 在设置新 eMMC 的容量前请求稀疏分配。复制镜像时，首次遇到全零区间也会向目标文件系统发送该请求。驱动器不支持时，仍按原流程定位、写入和校验长度。可在启用稀疏文件的 NTFS 临时目录运行 `cargo test --locked -p velalab-emulator --lib ntfs_copy_marks_zero_extents_sparse -- --ignored`。该测试核对首尾内容、零区间和稀疏标志，并通过 `FSCTL_QUERY_ALLOCATED_RANGES` 检查中间对齐的 64 KiB 未占用物理簇。查询只用于目标机测试，生产复制不据此跳过源文件。实际磁盘占用由宿主文件系统决定。仍需预留一个完整镜像的空间。该锁约束通过 VelaLab 启动的实例，不能阻止绕过宿主直接操作存档的其他程序。

按 [Linux 或 Windows 构建说明](BUILD.md) 准备依赖。普通单测使用临时目录和合成镜像。实机型测试标为 `ignore`，需要已构建的管理进程、QEMU、Guest Tools 和指定全量 OTA，缺少 OTA 时沿用创建实例的下载流程。请设置独立的 `VELALAB_HOME` 后在仓库根执行。

```bash
cargo test --locked -p velalab-emulator --lib offline::
cargo test --locked -p velalab-emulator --lib exclusive_access_starts_only_after_quit -- --ignored --nocapture
```

第二条命令在新建的手环 9 `n66@3.1.32` 上验证运行中拒绝离线访问、在线文件往返和正常停机后独占。

隔离测试使用数据目录下的临时实例。文件系统和 ROMFS 往返测试启用 Guest Tools，保留默认的伴侣连接流程。每次启动仍要求原厂系统为 `Ready`，并核对新随机数回显。它们不授权首次配对，也不以蓝牙连接成功为前提。克隆、恢复出厂和升版试验则显式授权 `zh_CN` 开发初始化，并通过虚拟伴侣核对原厂服务。通过后清理测试临时目录，失败时保留输出中的目录和日志。

## ROMFS

`Offline::romfs` 支持直接放入 NAND 的 `resource` 和 `audio_img`，GPT 上的 ROMFS 分区，以及 YAFFS2 系统卷内的 `<卷名>.bin`。例如 `n66` 的 `misc` 对应 `/system/misc.bin`，系统挂载为 `/resource/misc`。打开时遍历实际目录指针，校验超级块、各节点头部、偏移、重复名、硬链接目标、目录循环和范围重叠，兼容原厂镜像中按扇区对齐的空隙。可列目录、按路径提取普通文件、导出超级块声明长度内的完整镜像。发现链接时不会跳转至目标。

Watch S5 的 `store` 空卷有两种形式。核对 17 份全量包的 `vela_store.bin`，物理长度都是 1024 字节。`p62` 和 `p62lte` 的 4.x 四份包声明 96 字节，带 `.` 和 `..` 目录项。其余十三份包只有 32 字节的超级块和卷名，后面全部补零。仅在 S5 的 `store` 分区识别这种占位卷，核对校验和、卷名和补零后列出空目录。导出为 32 字节，整卷恢复也接受原厂 1024 字节格式。其他分区仍要求完整根节点。这项检查不能证明原厂服务已经挂载该卷。

只接受同卷名且容量允许的整卷替换。输入上限 512 MiB，镜像末尾只允许零或擦除填充。ROMFS 校验只覆盖格式规定的范围，不能证明文件内容来源。替换不会更新原厂 OTA，也不会自动重刷独立外设。BES 配有独立 GNSS 程序的卷必须保留程序内容。玄戒的 `vendor` 必须保留 GNSS、触控、NFC 三个程序的文件名、偏移、长度和内容。`xring.json` 记录最初导入的分区信息，替换不会更新其中的整卷长度与 CRC。系统卷剩余擦除块不足时，即使新旧 ROMFS 大小接近，内嵌文件替换也可能失败。

```bash
cargo test --locked -p velalab-emulator --lib offline::romfs
cargo test --locked -p velalab-emulator --lib independent_sector_aligned_romfs -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib romfs_round_trip -- --ignored --nocapture --test-threads=1
cargo test --locked -p velalab-emulator --lib cached_audio_round_trip -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib cached_xring_vendor -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib cached_s5_store_formats_round_trip -- --ignored --nocapture
```

第二条独立格式校验需要 PATH 中有 `genromfs`。使用它创建包含中文目录、硬链接、扇区对齐文件的镜像，验证目录和提取结果。第三条命令使用 `n66@3.1.32` 的系统卷内嵌镜像、`q66@4.100.179` 的 NAND 资源卷、`q63@4.101.020` 的 GPT 快应用卷和 `o65m@3.110.078` 的玄戒 `vendor`。每个测试只在自己的临时实例上替入含额外普通文本标记的完整镜像，启动读取后关机恢复原卷，再次启动核对标记消失。

第四条仅需缓存 `q65@4.100.121` 全量包。按真实 AP 的 `audio_img` 页范围把修改后的整卷写入临时 NAND，核对卷内 `vela_audio.bin` 的 2,254,420 字节数据和相邻分区边界。这个格式测试不会启动手表，也不能验证音频播放。

第五条遍历已注册的玄戒机型与版本。读取时给全量包加共享锁，核对原包长度和 SHA-256，再从 ZIP 提取原厂镜像。实测 `o62m@3.1.115` 和 `o65m` 的 `3.110.029`、`3.110.075`、`3.110.078`。四份 `vendor` 均可附加无关文件，分别改动 GNSS、触控或 NFC 程序的一个字节则拒绝替换。测试从 NFC 目录独立选取机型所用的程序。例如 `o65m` 同含 `sn100.esfwu` 和 `D11A06.bin`，连接 THN31 的机型实际使用后者。

第六条从 `p62@3.102.035` 和 `p62@4.103.055` 的缓存全量包读取 `vela_store.bin`。用临时稀疏 eMMC 上构造的 GPT 和相邻哨兵分区验证整卷替换。实测拒绝尾部非零的占位卷，依次写入新版原包的 1024 字节、旧版的 32 字节导出镜像和旧版原包的 1024 字节，读回的逻辑镜像分别为 96、32、32 字节，根目录均为空，相邻分区哨兵保持原值。测试不启动固件。

## YAFFS2

按注册表制备和逐文件比对的方法见 [NAND 原包与关机卷核对](NAND.md#原包与关机卷核对)。

`Offline::files` 支持主 NAND 的 `data` 卷，以及系统资源以 YAFFS2 存放的机型上的 `system` 卷。按 [AP 分区表](NAND.md) 约束页范围，路径采用[分区内路径与操作](#分区内路径与操作)的约定。每页 2032 字节有效负载、16 字节带内标签、64 字节带外区。按擦写块序号和页位置逆序解析最新对象、尺寸缩小、移动遮蔽和删除标记。链接和特殊对象只列出，不跟随或修改。保留 `lost+found` 名称。普通文件名最长 255 个 UTF-8 字节。

写入仅向完整擦除块追加新版本，不在宿主机运行垃圾回收。每批至少保留 5 个空闲块给固件。空间不足、非预期标签、检查点或未识别空块内容时拒绝修改。离线操作没有重写旧块，删除文件也不会立即抹去所有历史数据。

```bash
cargo test --locked -p velalab-emulator --lib offline::yaffs
cargo test --locked -p velalab-emulator --lib guest_and_offline_yaffs -- --ignored --nocapture --test-threads=1
```

第二条命令在 `n66@3.1.32` 和 `q66@4.100.179` 分别验证关机新建、失败批次不发布、启动读回并写入、再次停机后核对和修改、再启动读回。

## 分区内路径与操作

YAFFS2 和 exFAT 共用入口 `Offline::files(分区名)`。返回的只读视图可在同一文件句柄上列多个目录和提取多个文件，期间只建立一次索引。关机独占锁用于隔离其他会话。同一会话可同时打开多个只读视图。修改原实例镜像要求独占借用 `&mut Offline` 或取得会话所有权，防止同一会话中的两批修改以各自的旧副本互相覆盖。释放视图后，用 `edit_files(分区名, 操作列表)` 提交一批同卷修改。写入始终在私有副本上重新索引，按卷格式写入并再打开验证。后续读取请另建视图。`romfs(分区名)` 返回只读镜像副本，`replace_romfs(分区名, 镜像)` 独立执行整卷替换。工厂卷不开放通用文件编辑。

卷名与路径分开传递。路径相对于所选卷，以 `/` 开头。例如在 `data` 卷中使用 `/app/test`，设备上对应 `/data/app/test`。拒绝空路径、重复分隔符、控制字符、反斜杠以及 `.` 和 `..` 路段。路径始终由镜像解析器使用，不能拼成宿主文件路径。

目录项描述名称、类型和字节数。读取普通文件需要给出大小上限，不跟随链接。可写文件系统支持同卷批量创建目录、写入文件、移动和删除。写入已有文件需要显式允许覆盖。删除目录时必须为空。任一操作失败即丢弃暂存镜像。卷内移动不覆盖同名对象。

## exFAT

在 eMMC 上，`Offline::files` 按 GPT 分区名定位卷。BES 的用户数据卷名为 `data`，玄戒为 `user_data`。支持 512 字节扇区、4 KiB 到 128 KiB 簇、单 FAT、最大 4 GiB 的干净卷。验证主备引导区、簇链、分配位图、大写映射表、文件名散列和目录项校验。遍历全部目录以识别交叉引用，目录空间总计限制为 64 MiB。

支持连续流、离散簇链、空文件、UTF-16 长名称和按卷内映射表查找。有效长度之后的内容读作零。修改后同时更新 FAT、位图、容量占用、目录记录和校验值。写入时采用显式 FAT 链，保留同目录其他记录的顺序。清理已删除项目的目录槽位，只重写发生变动的目录。拒绝脏卷、未知活动目录项、无效簇链、覆盖只读文件和链接，不自动运行修复工具。

```bash
cargo test --locked -p velalab-emulator --lib offline::exfat
cargo test --locked -p velalab-emulator --lib independent_fsck -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib independent_exfatprogs -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib q63_guest_and_offline_exfat -- --ignored --nocapture
```

第二、三条是可选独立校验，要求 PATH 中有 exfatprogs。第二条使用项目生成的卷，第三条调用 `mkfs.exfat` 在新的临时文件上分别按 4 KiB 和 32 KiB 簇格式化。两者均在离线编辑后用 `fsck.exfat -n` 检查。第四条使用 `q63@4.101.020`，覆盖关机创建、开机读写、再次关机核对与移动重命名、再次开机读回。

### 玄戒 eMMC 和 Guest Tools 交叉检查

```bash
cargo test --locked -p velalab-emulator --lib o62m_guest_and_offline_exfat -- --ignored --nocapture
cargo test --locked -p velalab-emulator --lib o65m_guest_and_offline_exfat -- --ignored --nocapture
```

用关机编辑器在 `user_data` 卷创建目录和 100,003 字节文件，故意让下一批操作的最后一步失败，核对卷内文件仍在。原厂系统启动后，从 `/data` 读回原内容，覆盖为 35,000 字节并写入第二个文件。关机后重新解析固件写回的 GPT 和 exFAT，核对两份内容。删除第二个文件，将第一个缩短为 `last` 并改名，同时移动目录。再次开机后由 Guest Tools 读回 `/data/offline-ok/renamed` 并逐字节核对。

Linux 上分别使用两个新的临时实例，`o62m@3.1.115` 用时 337.86 秒，`o65m@3.110.078` 用时 223.58 秒。两组均在两次冷启动到达 `Ready` 后读回预期字节，蓝牙状态为未连接。

早期对照中，`o65m@3.110.078` 第二次请求开发初始化时等待 SPP 超时。显式清除后续开发初始化授权、保留原实例再冷启动，93.14 秒到达 `Ready`，能读到上述 4 字节。未授权首次配对的 `o62m@3.1.115` 曾在第二次冷启动等待 180 秒后超时，另行诊断收到 Guest 回显，此时固件内时间只过了 7.961 秒。保留现场单独冷启动，101.21 秒后 `Ready`，同样读到 4 字节。两次单独复查都在蓝牙未连接时完成，均不计入双启动测试通过次数。

### 玄戒的原包与制备结果

```bash
cargo test --locked -p velalab-emulator --lib cached_xring_emmc_volumes -- --ignored --nocapture
```

使用 [ROMFS 检查](#romfs)中的四份玄戒全量包，按注册表一次只制备一个临时实例。逐项核对 ZIP 文件头中的 ROMFS、主备 GPT 分区大小和关机读出的全部逻辑字节。用独立的 ROMFS 目录解析结果检查 `xring.json` 内三个外设程序的文件名、绝对位置和长度，并逐字节核对发给 QEMU 的独立镜像。最后打开 `user_data` 和 `ppt` 的 exFAT，检查引导标记。测试没有启动设备。

| 固件 | 核对的 ROMFS 数量 | `user_data` 在 `emmc.img` 内的起点 |
| --- | ---: | ---: |
| `o62m@3.1.115` | 9 | 649 MiB |
| `o65m@3.110.029` | 8 | 408 MiB |
| `o65m@3.110.075`、`o65m@3.110.078` | 各 8 | 410 MiB |

这里的起点包含镜像前 4 MiB 的 RPMB。四份原包中 `user_data` 均为 2 GiB。即使卷容量相同，`o65m` 跨版本的原始偏移也相差 2 MiB。此处没有验证数据迁移或蜂窝通信。

另在 `o65m@3.110.078` 上执行 `o65m_vendor_romfs_round_trip`，用时 139.30 秒。在 `/vendor` 读回标记，关机后按原厂改写的 GPT 找到同一卷并恢复，再次冷启动确认标记消失。两次均达到 `Ready`，Guest 回显正常，蓝牙未连接。这次只验证文件系统，没有等待伴侣校时。

## eMMC 分区定位

关机访问 eMMC 时先校验主备 GPT 表头、表项数组、两份 CRC、分区名、分区范围和实际磁盘容量。发现表项重叠或主备不一致时拒绝访问。BES 的用户区从镜像起点开始，玄戒的用户区从独立 RPMB 区之后开始。所有 GPT 地址先按用户区换算，读写不会落入 RPMB。

实测玄戒 `o65m@3.110.078` 和 `o62m@3.1.115` 首次开机后会改写 GPT。两款手表把表项数从 128 改为实际的 25 或 27，备份表头移到倒数第二个扇区。备份表头中的表项起点仍写 2，实际副本在该表头前 32 个扇区，末扇区还保留旧表头。只按校验通过的主表头选择布局，核对两个有效表头、两份物理表项及零填充，禁止分区侵入备份表。对这种改写后的布局还会校验 `xring.json` 中原始机型、版本、磁盘容量和逐项名称、绝对偏移及容量。任何一项不符即中止。

```bash
cargo test --locked -p velalab-emulator --lib offline::gpt
```

## LittleFS 工厂分区

`factory_info` 读取虚拟设备的 DID、序列号、蓝牙 MAC 和两个根元数据块的状态。回执不包含配对配置。制备时把 `factory.prop` 与 `factory.prop.bkup` 内联存放在 4096 或 8192 字节的擦写块内。

BES 手表可能在首次挂载时把 4 KiB 卷从 LittleFS 2.0 升至 2.1。实测 `o62@3.101.47` 停机后的新根含四次提交，新增 `doubat.health` 后两个工厂文件的编号顺延。此时逐条解码标签、重放插入和内联内容更新，验证超级块参数、各次提交的 CRC、已有的 FCRC 和填充。要求两块版本相邻，按文件名读到的四份属性相同。`o62lte@3.102.47`、`o63@3.100.006` 停机后也能读取两份根。遇到分拆目录、外置文件、删除以及尚未识别的标签时中止。

`restore_factory_mirror` 仅在一个根块完全擦除、另一块与制备格式逐字节一致且工厂 MAC 与实例记录一致时补回空块。两个块都完整时无需修改。两个块都为空、非空副本损坏或仅剩一块且其中含新增提交时拒绝修复。这里没有开放任意 LittleFS 写入。

```bash
cargo test --locked -p velalab-emulator --lib offline::littlefs
cargo test --locked -p velalab-emulator --lib restored_mirror -- --ignored --nocapture
```

第二条命令在新的 `q66@4.100.179` 临时实例上擦除一个元数据块，恢复后启动系统、核对表盘服务，再关机核对工厂标识。

## 恢复出厂

`Offline::factory_reset` 使用记录中的全量 OTA，或调用方明确指定的本地全量包。必须能通过当前机型、版本及包结构校验，缺少文件时不会自行联网。先在实例目录内制备全套新镜像，保留实例键、UUID、显示名、板型、固件版本、虚拟硬件身份、调试服务开关和开发初始化授权。虚拟伴侣和设备配对记录一起重新生成。若已授权开发初始化，下次启动依照该授权重新进行首次配对及语言设置。

BES 固定出厂记录按具体类型核对 MAC、机型字段或记录校验值。LittleFS 只继承工厂标识，其余配置从全新制备结果取得。XRING 重新生成 eMMC 和配套 NVRAM，主机记录中的虚拟蓝牙地址不变。实例目录中的历史运行日志保留，已安装应用、用户文件与系统运行期修改会清除。此操作不能用作整目录安全擦除。

所有制备工作成功后才开始替换机型拥有的文件。先把 `device.json` 移至备份目录，最后才放入新的实例记录。普通失败先回滚镜像，再恢复实例记录。备份清理失败单独报告，不改变替换已成功的结论。宿主在多文件替换中途崩溃时无法保证整体原子性，需保留 `.reset-*` 目录供人工核查，不能直接启动混合状态的镜像。
