# 云信 IM UIKit for Rust · 10.0.0-beta

基于 Rust、GPUI 和 nim Rust SDK 的 PC 端 IM UIKit。界面结构和核心交互参考 `im-kit-electron-ui`，SDK 固定为 `nim = 10.11.20-beta.5535`。

## 快速开始

在包含本项目 `Cargo.toml` 的目录下执行下列命令。需要支持 Rust 2024 的工具链，macOS 需要安装 Xcode 和命令行工具。首次构建会下载依赖和云信 SDK 原生库。

```bash
cargo run --locked
```

在登录页填写自己应用的 AppKey、IM 账号和对应的 Token。请使用专用测试账号，妥善保管登录信息。默认使用云信 SDK 的应用配置。短信登录需要另行配置用户中心。

## 已实现

- 固定账号登录、欢迎页、账号 Token 和手机号验证码登录
- 登录页 App Key、账号、Token、手机号、短信验证码输入
- 短信验证码发送接口和 60 秒倒计时
- 可选登录信息持久化和自动恢复
- 顶部搜索弹窗、好友和群聊分区、全局消息检索、会话栏拖动、导航栏未读红点、置顶、免打扰、标记已读和删除会话
- 在线状态、断线和重连提示、被踢下线后返回登录页、非好友隐私提醒、头像名片及备注编辑
- 会话摘要表情和群聊提及提醒、单聊已读图标、群消息已读进度、已读和未读成员列表
- 消息历史、实时收消息、文本、图片、音频、视频、文件、位置和自定义消息发送
- 消息回复、编辑、撤回、删除、PIN、快捷评论、收藏、转发和已读回执
- 撤回、删除、PIN、快捷评论和消息更新事件同步
- 消息列表向上加载历史，定位后支持双向翻页、保持阅读位置、提示新消息和回到底部
- 右侧聊天记录抽屉和全局消息搜索，支持本地和云端检索、分页、关键词高亮及点击定位
- 消息多选、合并转发、嵌套聊天记录、批量删除确认
- 用户头像、预置群头像和姓名缺省头像，后台加载图片资源并按尺寸缓存
- 好友、群组和好友申请列表
- 添加好友、删除好友、好友备注编辑、加入黑名单、黑名单列表和移出黑名单
- 同意和拒绝好友申请
- 群组搜索、创建群组和讨论组、申请入群、退出群组和群资料编辑
- 会话设置抽屉、单聊预选好友建群、群资料、群昵称、查找成员、邀请和移出成员、管理员、群权限、群禁言、转让群主和解散确认
- 通讯录搜索、联系人详情和实时关系事件同步
- 个人昵称和个性签名编辑
- 简体中文与英文切换、窗口关闭偏好、桌面在线时手机推送、免打扰和黑名单设置
- 图片、音频、视频和文件选择器，独立的待发送附件、移除、进度、上传速度和取消，附件路径支持空格
- 图片缩放预览、文件类型图标、保留后缀的长文件名、SDK 下载保存、macOS 内嵌音视频播放和桌面通知
- 消息右键快捷菜单、危险操作确认弹窗、自动消失 Toast 和空状态反馈
- 兼容 Electron 的消息收藏、分页、附件预览、转发和删除确认，转发弹窗支持最近会话、好友、群组三类目标搜索、单选、留言和确认发送
- AI 数字人多轮问答、独立草稿、流式更新、停止生成、Markdown 回复及可选的本机记录
- 自建机器人列表、创建与编辑、名片、配置复制、刷新 Token 和删除确认，以及独立子会话
- 群申请和群邀请事件接收、通讯录待处理项、同意和拒绝操作
- 本地与云端会话、云端会话分组成员维护和分组筛选
- 群聊 @ 成员和所有人、消息悬停工具条、表情快捷评论和计数，输入框与评论面板共用 70 个 Electron 表情资源
- macOS Accessibility 原生控件桥，默认完全关闭，转发弹窗输入和操作也纳入桥接

## 数据层

[`src/lib.rs`](src/lib.rs) 导出 `im_kit_rune_ui::{model, sdk, store}`。默认的 `desktop` feature 编译 GPUI 窗口。需要单独检查数据层时，在项目目录运行以下命令。

```bash
cargo check --locked --lib --no-default-features
cargo tree --locked --no-default-features -e normal --depth 1
cargo test --locked --lib
```

状态拆分沿用 Electron 版 UIKit 的 RootStore 设计。每个应用实例持有一个 [RootStore](src/store/mod.rs)。Store 不持有 GPUI 实体、窗口句柄或登录凭据。

| 模块 | 职责 |
| --- | --- |
| [登录配置和短信倒计时](src/store/login.rs) | 解析登录模式、校验手机号和验证码，按单调时钟计算剩余秒数 |
| [桌面偏好](src/store/desktop.rs) | 语言和关闭行为按应用数据目录保存，切换账号后继续使用 |
| [ConversationStore](src/store/conversations.rs) | 本地与云端会话、排序、置顶、免打扰、已读、分组成员和筛选 |
| [会话提示](src/store/conversations/indicators.rs) 与 [在线状态](src/store/presence.rs) | 未读提及、单聊已读时间、在线订阅、批量更新和重试 |
| [消息回执](src/store/messages/receipts.rs) | 单聊最新消息和群聊分批确认、已读人数、成员详情、过期请求过滤 |
| [RobotStore](src/store/robots.rs) 与 [TopicStore](src/store/messages/topics.rs) | 自建机器人、子会话列表、历史、草稿、首条消息和 SDK 回调合并 |
| [MessageStore](src/store/messages.rs) 与 [历史分页](src/store/messages/paging.rs) | 历史与实时消息合并、双向分页、跳转和返回、撤回、删除、已读回执 |
| [编辑与发送](src/store/messages/composer.rs) | 按会话保存草稿、附件和回复目标，管理编辑、发送、进度、取消和失败恢复 |
| [消息操作](src/store/messages/actions.rs) 与 [搜索](src/store/messages/search.rs) | 标记、按账号区分的快捷评论、下载、本地与云端检索、分页和消息上下文 |
| [多选](src/store/messages/selection.rs) 与 [转发](src/store/forward.rs) | 选择快照、批量删除、单条转发、合并记录的序列化、上传、发卡与解析 |
| [ContactStore](src/store/directory.rs)、[关系操作](src/store/relationships.rs) 与 [群权限](src/store/team.rs) | 好友、群、群成员、申请、黑名单及好友搜索 |
| [CollectionStore](src/store/collections.rs)、[SettingsStore](src/store/settings.rs)、[AiStore](src/store/ai.rs) | 收藏、个人资料、手机推送、免打扰及各机器人的流式回复 |
| [Playback](src/store/media.rs) 和 [Notifications](src/store/notifications.rs) | 媒体传输、临时文件、通知过滤和点击目标 |
| [群聊提醒](src/store/messages/mentions.rs) 和 [跨端消息](src/store/wire.rs) | UTF-16 提醒区间、成员和禁言状态、收藏和合并记录的消息格式 |

登录成功后，`RootStore::login` 建立新的登录会话。[事件模块](src/store/events.rs) 按登录模式订阅本地或云端会话，并合并连接、登录、在线状态、消息、子会话、好友、群组、用户和设置事件。云端模式还会订阅会话分组事件。`RootStore::apply` 更新状态并返回需要窗口执行的操作。GPUI 负责调度请求、更新输入实体、滚动、焦点和弹窗。退出登录时取消订阅和 AI 流，重置 Store。旧登录周期的回调会被丢弃，即使重新登录同一账号也不会写回。

聊天窗口首次拉取最近 100 条消息。向上滚动到距顶部 50 像素内时，按每页 100 条查询更早的消息。[滚动定位组件](src/ui/scroll.rs) 在绘制前按消息 ID 和原来的像素偏移恢复位置。点击搜索结果后，目标消息居中并高亮 800 毫秒。若搜索结果和最新消息之间还有未加载的记录，向下滚动会继续补齐。点击“回到底部”可直接返回最新消息。

当前窗口活跃且停在底部时，收到新消息会自动跟随。窗口失焦时，收到消息不会因聊天页可见就自动标记已读。在阅读历史、搜索定位或多选期间收到消息，显示“您收到了新消息”悬浮提示，点击提示或滚动到最新消息可标记已读。重复投递、已删除或已撤回的消息不会触发新提示。

消息历史、成员加载和搜索使用独立的请求版本。删除、撤回及清空历史期间返回的旧结果不会恢复被移除的消息。默认使用本地会话。设置中的“云端会话”按应用和账号保存，下次登录时通过 SDK 的 `enable_cloud_conversation` 生效。订阅、打开、已读、删除和置顶始终使用本次初始化时选定的服务。会话分组仅在云端模式可用。设置面板中手机推送和免打扰通过 SDK 更新。默认使用本地搜索。“云端搜索”独立于云端会话服务，按应用和账号保存。修改后立即废弃旧查询，并在下次登录时恢复该账号的选择。

## 主窗口与消息交互

- 从侧栏设置菜单选择简体中文或英文，界面立即更新。登录界面、占位文字、生成的消息摘要和系统通知随语言切换，用户输入的昵称、文件名、消息原文和草稿保持原样。[语言和关闭偏好](src/store/desktop.rs) 原子写入数据目录中的 `window-close-config.json`。
- 登录页关闭窗口直接退出。登录后，点击关闭或按 ⌘W 会按[关闭设置](src/window_close.rs)执行。默认每次询问，可选最小化到程序坞或退出应用。弹窗支持方向键、空格记住选择、Enter 确认、Esc 取消并恢复焦点。可在设置中改回每次询问。⌘Q 直接退出。
- macOS 的程序坞菜单提供“显示窗口”和[“关于”](src/about.rs)。应用菜单也可以打开“关于”。版本随 Cargo 包更新。编辑菜单的撤销、重做、剪切、复制、粘贴和全选与输入组件共享同一套 GPUI 操作。
- [顶部搜索](src/global_search.rs)在任意页面打开 800 × 450 像素的弹窗，距顶部 100 像素。输入时按好友备注、昵称、账号、讨论组和群名过滤，排除黑名单中的好友。点击结果进入对应会话。按 Enter 或点击“查找聊天记录”使用当前本地或云端检索设置。按 Esc 退出，保留原会话草稿。
- [会话栏](src/conversation_list.rs)默认宽 250 像素，拖动 3 像素分隔条可在 240 至 400 像素之间调整。每行高 65 像素，头像 36 像素，标题 14 像素，摘要和时间 12 像素。免打扰会话使用红点。在线状态按每批 100 个账号订阅 7 天。顶部 36 像素提示栏随 SDK 连接状态切换。
- [用户名片](src/user_card.rs)可从单聊标题、消息头像和已读成员列表打开。编辑好友备注后按 Enter 或失焦保存。删除好友和加入黑名单需确认。输入框独立维护占位文字，切换联系人或更新备注不改写草稿。
- [验证消息](src/store/directory/requests.rs)按申请人与接收方去重。群申请按群、动作和操作人去重。打开列表时按具体记录写入已读状态。待审批项会保留，写入失败会恢复角标。
- 点击[引用消息](src/store/messages/references.rs)跳到原消息并高亮。父消息不在已加载记录中时按引用查询。发送失败后可悬停红色感叹号查看原因。普通会话点击重发时保留原消息 ID、引用和提及，不覆盖当前草稿。触发敏感词后禁止重发。
- 右键撤回消息立即执行，超过两分钟会提示超时。[撤回提示](src/store/messages/recalls.rs)随会话切换保留，当前登录最多缓存 256 条。本人撤回的文本在两分钟内可重新编辑，过期自动移除入口并释放用于再编辑的原文。离线和漫游通知不会重开编辑期限。
- 群消息的 `yxAitMsg` 包含自己或 `ait_all` 时，未读会话显示“[有人@我]”。Store 按消息 ID 跟踪多条提醒，处理修改、撤回、删除、历史清空和已读事件。普通文本中的 HTTP 和 HTTPS 链接可点击，多选时禁用跳转。
- 发送、回复和转发时请求已读回执。窗口活跃并查看最新消息时，单聊确认对方最新一条消息，普通群按每批最多 50 条确认开启回执的消息。群消息旁的 14 像素圆形图标显示已读进度。部分已读时可点击查看已读和未读成员，点击头像打开名片。全部已读或无人已读时不打开详情。查询失败可重试。
- 创建讨论组时自动生成名称和头像，使用普通群类型及 Electron 的 `im_ui_kit_group` 扩展，允许成员邀请和修改资料。识别 SDK 讨论组标记和该扩展。讨论组设置隐藏群昵称、置顶、群管理与转让入口。创建者退出会解散讨论组，确认弹窗会说明后果。

## 数字人与自建机器人

[数字人](src/bot_chat.rs)按账号分别保留草稿和问答。下一轮只向同一数字人提供最近 10 轮成功问答作为上下文。“保留本机记录”默认关闭，开启后按应用、登录账号和数字人隔离保存最近 100 轮，单份上限 2 MiB。数据为明文 JSON，通过临时文件原子替换，macOS 文件权限仅限当前用户。不会保存草稿和还在生成的回答。关闭前需确认删除对应的本机文件。

[自建机器人](src/robots.rs)使用 SDK 的用户级机器人服务。名称最多 15 个字符，每个账号最多创建 10 个。配置串默认遮罩，只有主动复制时才写入剪贴板。机器人 Token 不写入 Store。刷新 Token 和删除机器人都需要二次确认。

[子会话栏](src/topics.rs)只在自建机器人单聊中出现，宽 240 像素，行高 58 像素。支持新建、标题搜索和高亮、未读、摘要、重命名、删除确认及首条消息失败重试。列表和历史每页 15 条。列表从 SDK 本地线程中选取最新回复作为摘要，跳过根消息和已删除的回复。文本摘要保留 30 个字符，文件显示类型和文件名。打开子会话后按页查询历史。草稿和上传分别按父会话及子会话隔离。用户新建空白子会话时，发送首条消息才创建服务端记录。

[Markdown](src/ui/markdown.rs)用于数字人回复、流式消息和自建机器人子会话回复，支持标题、列表、引用、代码、表格、链接和图片。HTML 作为普通文字显示，链接仅允许 HTTP、HTTPS、mailto 和 tel。图片使用已有的 HTTPS 云信存储地址校验和解码限制，其他地址保留替代文字。

## 运行

账号 Token 登录可以通过环境变量预填登录页。

```bash
export NIM_APP_KEY="your-app-key"
export NIM_ACCOUNT="your-account"
export NIM_TOKEN="your-token"

cargo run --locked
```

登录界面由 `NIM_LOGIN_MODE` 控制。macOS 调试脚本会转发该设置和 `NIM_SMS_API_BASE_URL`。

| 模式 | 首屏 |
| --- | --- |
| `fixed` 或留空 | 固定账号表单，实时列出缺少的字段。AppKey、账号和令牌都填好后才可登录 |
| `dynamic` | 欢迎页，点击“注册/登录”后进入验证码页 |
| `sms` | 直接进入验证码页，可切换账号 Token |
| `full` | 直接进入账号 Token 页，可切换验证码登录 |

手机号只保留 11 位数字，验证码最多 8 位，保留前导零。失焦时显示校验提示。发送成功后等待 60 秒才能重发。未配置短信服务时，发送按钮和回车提交均不可用。用户中心请求在后台运行，超时 15 秒。

手机号验证码登录需要配置对应应用的用户中心地址。手机号可以手动填写或用环境变量预填。

```bash
export NIM_APP_KEY="your-app-key"
export NIM_LOGIN_MODE="sms"
export NIM_MOBILE="your-mobile"
export NIM_SMS_API_BASE_URL="https://your-user-center.example.com"
```

登录缓存默认关闭。勾选“记住登录信息”或设置 `NIM_REMEMBER_LOGIN=1` 后，登录成功时将提交的资料原子写入 `NIM_DATA_DIR/login-profile.json`。此文件包含明文令牌，macOS 上仅当前用户可读写。请将数据目录放在仓库外。设置 `NIM_AUTO_LOGIN=1` 会在存在有效缓存或同时提供 `NIM_APP_KEY`、`NIM_ACCOUNT`、`NIM_TOKEN` 时自动登录。退出登录会删除该缓存。

SDK 本地数据默认写入当前用户的应用数据目录。macOS 使用 `~/Library/Application Support/NIM IM UIKit`，Linux 使用 `$XDG_DATA_HOME/nim-im-kit-rune-ui` 或 `~/.local/share/nim-im-kit-rune-ui`，Windows 使用 `%LOCALAPPDATA%/NIM IM UIKit`。也可以用 `NIM_DATA_DIR` 指定绝对路径，避免从 `.app` 启动时将当前目录解析到不可写位置。

测试环境可通过 `NIM_LBS_URLS` 和 `NIM_LINK_URL` 覆盖 SDK 的 native LBS 与 TCP 长连接地址。多个 LBS 地址可以用逗号、分号或空格分隔。Rune 使用 nim Rust SDK 的 TCP 链路，不使用 Web UIKit 的 `weblink-*:443`。如果误传了 `/lbs/webconf` 或 `weblink`，程序会将 LBS 转成 native `/lbs/conf`，并忽略 Web 长连接地址，继续使用 LBS 返回的 TCP 地址。

`NIM_NATIVE_TEST=1` 仅用于专用联调环境。可自行导出 `NIM_LBS_URLS` 或 `NIM_LINK_URL`，或在本机创建仅自己可读写的 `~/.config/nim-uikit-rust/native-test-env.sh`，用 `export` 设置网络参数。请仅加载自己维护的脚本。调试脚本没有内置测试地址或凭据。

仅当需要覆盖登录事件抄送环境时设置 `NIM_ROUTE_ENVIRONMENT`。专用网关的文件下载还需指定 `NIM_TEST_NOS_GATEWAY` 与 `NIM_TEST_NOS_BUCKET` 两个主机名。网关须与 HTTPS LBS 主机相同，存储桶仅可由该网关重定向访问。

## macOS 调试包

脚本编译程序、复制 nim 动态库并签名，默认将调试包安装到 `~/Applications/NIM Rune Debug/im-kit-rune-ui.app`，在用户主目录启动。资源已编入二进制文件，启动和登录无需读取“文稿”中的源码。请避免把 `NIM_DATA_DIR` 指向受保护文件夹。

```bash
./scripts/run-macos-debug.sh
```

设置 `NIM_BUILD_ONLY=1` 可仅打包和校验签名，不启动窗口。如果该调试包已在运行，此模式会保留运行中的实例并停止覆盖。默认使用 `dev` 构建。需要反复预览优化版时，设置 `NIM_BUILD_PROFILE=preview`，脚本将从同一构建目录取出程序和 NIM 动态库，安装到上述调试包位置。

普通启动时，脚本仅重启当前调试包。默认后台启动，窗口不强制置前，不注册全局键盘监听。可选的 `NIM_ENABLE_ACCESSIBILITY=1` 让 AppKit 根据当前绘制和裁剪区域生成辅助功能控件。App Key、Token 和短信验证码不进入辅助功能快照。交互验收优先使用下方的 GPUI 虚拟窗口。

如本机有稳定的签名证书，可用 `NIM_CODESIGN_IDENTITY` 指定签名身份。默认使用 ad-hoc 临时签名，重编后 macOS 可能重新判断应用身份。主动选择附件或保存文件仍受系统隐私设置约束。

## 本地构建与交互性能

在项目目录中按场景选择构建命令。

| 场景 | 命令 | 产物 |
| --- | --- | --- |
| 检查类型和借用错误 | `cargo check --locked` | 无可执行文件 |
| 调试界面、设置断点 | `cargo build --locked` | `target/debug` |
| 反复预览优化版 | `cargo build --locked --profile preview` | `target/preview` |
| 正式发布、性能及包体积验收 | `cargo build --locked --release` | `target/release` |

`preview` 继承发布配置，保留优化级别 3，开启增量编译，并用 `lto = "off"` 关闭单个 crate 内的 ThinLTO。这样修改一个页面时，可以复用更多已生成的代码。首次构建需单独编译依赖并占用额外磁盘空间。预览版的代码布局、体积和运行性能可能与发布版不同。

开发模式保留 UIKit 自身的调试信息，依赖库默认不生成调试信息。需要单步调试依赖源码时，可执行 `cargo build --locked --config 'profile.dev.package."*".debug=2'`。GPUI 的 X11 功能只在 Linux 和 FreeBSD 的普通桌面构建中启用。

已有发布依赖缓存且需要保留 ThinLTO 时，可以用 `CARGO_PROFILE_RELEASE_INCREMENTAL=true cargo build --locked --release`。首次执行需建立增量缓存。可在构建命令末尾加 `--timings` 查看 Cargo 编译耗时。

会话列表按 65 像素等高行使用 GPUI `uniform_list`，历史消息通过 `ListState` 按实际高度布局，预先测量可视区域附近的行。历史翻页保留原消息和像素偏移，搜索跳转只需测量命中项及周围少量消息。消息 Store 维护消息 ID 到行号的索引，顺序收消息直接追加，乱序或时间戳更新时再排序。搜索结果与最新消息之间存在间隔时，引用和跳转仅使用当前可见的历史区段。

在项目目录中运行以下离线基准可测输入、消息滚动、会话滚动和切换会话。预热 5 次后输出每轮耗时和 P50、P95、P99、最大值，单位为微秒。RUNE_PERF_ROWS 默认为 1000，控制每个会话加载的文本消息数，会话列表至少 1000 行。每次切换计入将预生成消息交给 Store 和重新布局的时间。测试使用 GPUI 虚拟窗口，计时截止至事件队列空闲，未经过显示器合成，不能作为实际屏幕帧率。

```bash
RUNE_PERF_ROWS=10000 RUNE_PERF_SAMPLES=100 cargo test --locked --release \
  --bin im-kit-rune-ui window_tests::performance::conversation_latency \
  -- --ignored --exact --nocapture --test-threads=1
```

## 自动化验收

常规测试包括[本机回环短信服务](tests/sms.rs)，核对请求头、请求体、成功和错误响应，不发送真实短信。界面测试在 GPUI 虚拟窗口内分发鼠标和键盘事件，无需切换桌面焦点或操作系统剪贴板。测试覆盖预填后的登录按钮、登录缺项和令牌遮罩、欢迎页、验证码失焦校验、语言切换、关闭偏好、IME、剪贴板图片和文字、撤销重做、Tab 顺序、表情插入、悬停操作、评论计数、右键目标、回复与编辑、多选转发、删除取消、附件草稿、会话切换、建群选人、聊天记录居中定位、跨页像素偏移、新消息提示和滚轮到底、机器人草稿、个人资料和设置。另有单聊预选好友、群设置二级页面、权限变化、群聊提醒、收藏分页与操作菜单、图片缩放、模拟取消上传、通知跳转和播放生命周期用例。macOS 测试通过 AVFoundation 读取合成的无声视频和 PCM 音频，校验时长、尺寸和首帧，不创建真实播放器、不弹出授权框。虚拟窗口能检查控件布局和事件，不能替代实体屏幕截图的像素比较。

```bash
cargo test --locked
cargo test --locked --bin im-kit-rune-ui window_tests
```

可单独执行双向格式测试。通过 `NIM_ELECTRON_DIR` 指定已安装 `node-nim` 的 Electron 项目目录，默认查找相邻的 `im-kit-electron-ui`，在临时目录中用模拟的合并记录和收藏消息验证 Rust 序列化、Electron 反序列化、重新序列化和 Rust 解析，全程无需登录。

```bash
cargo test --locked --lib store::forward::tests::electron_converter_roundtrip -- --ignored --exact
```

真实 SDK 验收默认忽略。运行 `window_tests::native_window` 前，请在仓库外准备含测试 App Key 和 Token 的私有登录缓存，并设置以下环境变量。

| 环境变量 | 用途 |
| --- | --- |
| `NIM_TEST_PROFILE_DIR` | 私有 `login-profile.json` 所在目录 |
| `NIM_TEST_ACCOUNTS` | 三个测试账号，英文逗号分隔 |
| `NIM_ACCOUNT` 和 `NIM_DATA_DIR` | 本次登录账号和独占的 SDK 数据目录，目录名必须等于账号 |
| `NIM_TEST_RUN` | 现有三人测试群“Rune 联调 ”后的标识，群里应有“群聊同步验收”消息，账号之间应已有好友关系和单聊历史 |
| `NIM_TEST_SEND_GROUP` | 可选。指定目标测试群 ID 后，校验群号、当前会话和三人名单。首个账号在已加载历史中找不到标记时发送一条验收消息，另外两个账号检查收取。默认不发消息 |
| `NIM_TEST_CLOUD_SNAPSHOT=1` | 仅供 `acceptance::native_cloud_snapshot` 单独运行。使用临时 SDK 目录登录，读取云端会话和分组，不修改日常配置 |
| `NIM_TEST_CLOUD_SEARCH=1` | 可选。通过设置面板开启云端检索，搜索已有群聊验收消息后恢复本地搜索 |
| `NIM_TEST_MERGE_GROUP` | 可选。指定三人测试群 ID，验证该群中已有的两条验收文本合并卡片、文件校验和原文。额外开启 `NIM_TEST_MERGE_SEND=1` 时，首个账号在未发现同样的卡片时发送一张 |
| `NIM_TEST_PRESENCE=1` | 验证好友在线状态订阅。真实窗口测试仅订阅指定的三个测试账号 |
| `NIM_TEST_ROBOTS=1` | 读取用户级机器人和已有子会话，打开创建弹窗后取消。不会创建、修改或删除机器人 |
| `NIM_TEST_RECEIPT` | 配合 `NIM_TEST_MERGE_GROUP` 使用。在核对群名和三人名单后，`inspect` 只读检查，`seed` 允许首个账号在缺少标记时发送一条回执消息，`ack` 仅让另外两个账号确认这条消息，`verify` 由首个账号回读人数和名单。默认关闭 |
| `NIM_TEST_READ_COUNT` | 首个账号预期收到的群消息回执人数，取 1 或 2。窗口测试会点击进度图标，只有一人已读时还会从成员列表打开名片 |
| `NIM_TEST_REACTION=roundtrip` | 可选。配合 `NIM_TEST_MERGE_GROUP` 运行 `acceptance::native_accounts`。仅首个账号在验证三人名单后对自己的指定测试消息点赞、回读并取消，有同一点赞时停止。默认关闭 |
| `NIM_TEST_IMAGE` | 需要设置 `NIM_TEST_MERGE_GROUP`。`verify` 校验已有测试图、缩略图和预览。`send` 允许首个账号在没有对应测试图时额外发送一张程序生成的 320×180 PNG |

在项目目录按账号顺序分别运行，避免与桌面实例共享数据目录。真实登录和打开会话可能更新已读状态。`acceptance::native_accounts` 在指定 `NIM_TEST_MERGE_GROUP` 时还会用已有记录验证双向翻页，读取实际收藏列表，在内存中构造收藏与转发消息，不写入收藏或发送转发。仅在准备测试数据时设置 `NIM_TEST_STEP`，该选项可创建测试关系和发送消息。

```bash
export NIM_NATIVE_TEST=1
source scripts/native-test-env.sh && \
  cargo test --locked --bin im-kit-rune-ui window_tests::native_window -- --ignored --exact
```

### 专项联调

以下检查都需要专用测试账号。除了上述私有登录配置，还应设置 `NIM_TEST_GROUP` 为已有三人测试群号。各登录进程独占数据目录。测试产生的消息及群变更通知可能留在历史中。

| 测试入口 | 开关和检查内容 |
| --- | --- |
| `window_tests::native_window` | `NIM_TEST_RECALL=1` 发送并撤回专用文本，检查摘要、切换会话和恢复原文。另开 `NIM_TEST_REEDIT_SEND=1` 发送修改后的文本，`NIM_TEST_REEDIT_TIMER=1` 等待实际两分钟检查过期。 |
| `window_tests::native_window` | `NIM_TEST_PASTE_RECALL=1` 通过虚拟剪贴板粘贴程序生成的 PNG，检查草稿保留并撤回该图。 |
| `window_tests::native_window` | 设相同的 `NIM_TEST_RECEIPT_MARKER`，使用至少六个字母或数字。第一位账号单独开 `NIM_TEST_SEND_RECEIPT=1` 发专用单聊和群聊消息。第二位打开群聊，第一位用 `NIM_TEST_READ_COUNT=1` 验证。第三位打开单聊和群聊，第一位用 `NIM_TEST_READ_COUNT=2` 验证。 |
| `acceptance::roundtrip::retry_group_reply` | 三端设相同的唯一标识 `NIM_TEST_RETRY`。第一位另开 `NIM_TEST_SEND_RETRY=1`，发送一条原文并对模拟失败的回复执行 SDK 重发。后两位回查提及和引用。 |
| `acceptance::roundtrip::media_recall` | `NIM_TEST_MEDIA_RECALL=1` 上传生成的图片和文件、回读字节、撤回。 |
| `acceptance::roundtrip::temporary_profile_and_team` | `NIM_TEST_ROUNDTRIP=1` 临时修改首位账号的头像、昵称、签名和专用群名，回读并恢复。 |
| `acceptance::roundtrip::group_roles_and_nick` | `NIM_TEST_ROLES=1` 临时变更两位普通成员的角色和群主的空群昵称，发送群昵称验收文本，再核对恢复结果。 |

### 群号、审批、邀请和管理权限

[群验证测试](src/window_tests/team_verification.rs)使用 GPUI 虚拟窗口和三个独立的 SDK 数据目录。只在专用账号、专用群中运行。三个账号须互为好友，依次为群主、初始成员、申请人。测试会创建群和真实验证消息，打开验证消息会写入已读状态。群操作通知可能保留在历史中。

沿用上述私有登录缓存、原生测试网络和账号配置。每个阶段设置 `NIM_ACCOUNT` 为操作账号，`NIM_DATA_DIR` 为该账号独占的测试目录，目录名与账号一致，重登复用同一目录。设置 `NIM_TEST_RUN` 为本轮唯一的至少 8 位字母数字标识，`NIM_TEST_APPROVAL_STEP` 为阶段名。

```bash
cargo test --locked --bin im-kit-rune-ui window_tests::team_verification::native_approval -- --ignored --exact --nocapture
```

1. 群主运行 `create` 时不设 `NIM_TEST_GROUP`。从群主的群列表读取新建群的群号，在后续所有进程设置 `NIM_TEST_GROUP`。测试会校验群号、群主和群名。该群默认自由加入、邀请无需同意。
2. 群主运行 `enable` 开启审核和邀请确认。群主保持 `deny` 或 `approve` 运行时，申请人在另一进程分别运行 `apply` 或 `wait-approval`。后者等待按钮切换成“去聊天”后进入会话。用 `observe` 可仅接收待办，之后可运行 `disable-approval` 再审批。
3. 申请人使用 `open`、`leave`、`verify-left` 核对入群、确认退群、重新登录后会话移除。申请人不在群中时群主可运行 `invite`，申请人用 `decline` 或 `join` 处理。邀请后可先用 `disable-consent` 关闭验证。用 `rejection` 检查拒绝通知，验证消息读取和处理相互独立。
4. 群主运行 `disable` 恢复两个开关。申请人用 `invalid`、`free` 分别检查无效群号和自由加入。群主用 `promote`、`demote` 改变初始成员角色，或用 `promote-guest` 将已加入的申请人设为管理员。成员运行 `watch-demotion` 时，群主可在另一进程执行 `demote` 以核对管理页退出。
5. 群主或管理员用 `restrict`、`allow` 切换群资料、邀请、@所有人和置顶权限。按实际身份用 `member` 或 `manager` 检查入口。用 `notices` 读取最近的群操作历史，需已有审批和邀请配置通知。结束后让第三人退群，撤销初始成员管理员，关闭两个开关。新建测试群可用 `restore` 恢复默认权限，保留群及其记录。

离线接收需与在线接收分开验证。重新登录看到在线接收过的记录只能证明本地持久化。

## 会话设置和群聊提醒

聊天右上角的设置抽屉宽 360 像素。单聊中“添加聊天成员”会预选当前好友。群聊支持二级页面，按 Esc 返回上一级。群昵称最多 15 个字符，按 Enter 或点击保存更新。移出成员、管理员变更、转让群主、解散和退出均需确认。确认时重新核对当前群和角色。群管理员功能开关控制管理入口的显示，不改变 SDK 权限。批量变更管理员时，先验证角色，再分别批量移除和添加。第二批失败时显示已完成的部分并刷新成员。

群内回复其他成员时在草稿末尾自动追加提及，已有相同账号的提及时不重复插入。群昵称优先于个人昵称，本地备注不会写入消息。群聊输入 `@` 选择成员，可用账号或昵称过滤。上下键选择，Enter 插入，Esc 关闭。选择器沿用输入框的焦点和撤销栈。草稿保存被选中的账号和文字范围，发送时按 Electron 的 `yxAitMsg` 格式生成 UTF-16 区间和推送目标。普通文本中的同名片段不会自动触发提醒。群管理中的“全体成员可 @所有人”使用 `yxAllowAt`，管理员模式下普通成员不会看到“所有人”。

收藏页按每页 20 条读取，距底部 70 像素时加载下一页。使用 Electron 的消息类型加 1000、服务端消息 ID 和 `collectionData.message`。仍可读取旧版 Rune 文本摘要。收藏里的语音没有转发入口，删除时需再次确认。收藏和合并记录共用媒体组件，解析时不采用其他设备传来的本地路径。

## 媒体和桌面通知

- 粘贴纯文本只更新草稿。聊天输入框粘贴图片或 macOS 文件时，在线且会话可发送会直接发送附件，保留文字草稿。文件选择和拖放仍需确认发送。粘贴文件使用私有临时副本，最大 100 MiB，超过 20 MiB 的图片按文件处理。切换会话会作废尚未处理完的粘贴请求。

- 图片按 560 像素高度适配，预览面板最小设计宽度 900 像素、高度 640 像素，小窗口会收缩。每次缩放 10%，范围 20% 到 300%，超出可视范围可滚动。关闭再打开会恢复默认比例。
- macOS 通过 AVFoundation 提取时长、视频尺寸和本地首帧。点击语音开始播放，再点停止。视频在当前窗口内使用 AVPlayerView。切换会话、撤回、删除或关闭预览会停止相应播放。远程播放和合并记录附件保存按块传输，限制 256 MiB 和 120 秒，临时媒体文件在播放结束或关闭后释放。格式支持依赖系统解码器。
- macOS 调试包中的“桌面消息通知”默认关闭。手动开启时才申请系统权限，后续登录静默检查。开关按应用和账号保存。通知过滤当前正在查看的聊天、重复消息、黑名单和免打扰会话。同一机器人下的其他子会话仍可提醒。点击通知会进入目标会话或子会话，注销后旧通知失效。直接运行未打包的二进制不申请通知权限。

## 表情与消息操作

悬停消息气泡可打开快捷评论、回复、转发及更多操作。多选期间停用悬停工具条和评论点击。点击评论可加入或取消，同一账号、消息和表情的重复请求会合并。SDK 评论读取按 50 条分批，后续翻页只补查新增或上次查询失败的消息。

[表情组件](src/ui/emoji.rs) 在编辑器中插入和 Electron 一致的文本标记，例如 `[大笑]`。消息气泡将已知标记绘制为图片，复制时保留原文。快捷评论使用 Electron 图标编号，例如 `[赞]` 对应 45。旧版 Rune 写入的索引 0 仍可显示和取消。评论关闭推送与角标。

## 消息命令

在消息输入框中可以直接输入普通文本，也可以使用以下命令创建 nim SDK 消息。

```text
/image /absolute/path/photo.png [width] [height]
/audio /absolute/path/audio.aac [duration_ms]
/video /absolute/path/video.mp4 [duration_ms] [width] [height]
/file /absolute/path/document.pdf
/location 39.9042 116.4074 北京市
/custom {"type":"example"}
```

[附件入口](src/attachments.rs)支持工具栏选择、聊天输入区粘贴截图、macOS Finder 复制的文件和拖入单个文件。只有主动粘贴时才读取剪贴板。粘贴的文字路径仍按普通文字处理。单个附件上限 100 MiB，超过 20 MiB 的图片按普通文件处理。截图会校验格式，必要时转为 PNG。切换会话后仍可返回预览和重试，移除或发送成功后释放临时文件。

点击发送时先发附件，文字草稿保留在原会话。上传完成前可取消。取消或失败后，待发附件和文字草稿保留在原会话，可重试或移除。点击图片可预览大图，右键可以下载。

右键“转发”发送单条消息。右键“多选”进入批量模式，支持勾选和整行点击。合并转发最多 100 条、嵌套最多 3 层，批量删除最多 50 条且需要确认。转发弹窗支持最近会话、我的好友和我的群聊，跨标签保留单个接收目标。按 Esc 逐层返回。确认发送后才上传合并记录。合并卡片和可选留言分别发送，留言失败会单独提示。

合并记录使用 Electron 的 101 类自定义消息和按行分隔的 UTF-8 文件。接收端读取时检查文件大小、消息数和卡片携带的 MD5。远程头像、照片和记录只允许受支持的 HTTPS 云信存储地址，逐跳验证重定向。测试网关仅在启用对应 native LBS 地址时生效。

## Rune UIKit 基础组件层

基础组件统一放在 [`src/ui.rs`](src/ui.rs)、[`src/ui/components.rs`](src/ui/components.rs) 和 [`src/ui/text_input.rs`](src/ui/text_input.rs) 中。页面只组合组件并绑定业务 action，不再为每个页面重复实现输入、选区、按钮和弹层状态。当前已建立以下组件。

- `RuneButton` 基础能力：Primary / Login / Default / Text / Danger、Small / Medium / Large、disabled、loading、hover、pressed
- `RuneTextInput` 真正的 GPUI 编辑组件：基于 `EntityInputHandler`、`ElementInputHandler` 和 `Window::handle_input`，支持系统 IME、UTF-16 选区、鼠标选择、复制、剪切、粘贴、Unicode grapheme 光标、双击选词、三击选段、按词移动和删除、Home/End、Shift 扩选、上下移动和密码遮罩
- `RuneTextarea`：由 `RuneTextInput::new_textarea` 创建，使用同一套 GPUI 输入协议，支持换行、多行绘制、Shift+Enter 插入换行、上下移动和多行选区。聊天输入区按实际换行自动增高至 4 行，行高 20 像素，超出后滚动。占位文字使用 `#c0c4cc`，不会进入编辑内容或草稿
- `RuneInput` / `RuneTextarea` 视觉 shell：Ant Design 风格的尺寸、焦点、禁用态、边框、圆角和 placeholder
- `RuneModal` / `RunePopconfirm`：遮罩、居中面板、确认操作和 Escape 关闭
- `RuneDropdown` / `RuneMenu` / `RuneMenuItem`：统一菜单尺寸、hover、禁用态和指针反馈
- `RuneCheckbox` / `RuneSwitch` / `RuneTabs` / `RuneList`：可复用的选中态、切换态、列表滚动和 tab 下划线
- `RuneToast` / `RuneTooltip`：成功/错误提示和 hover 辅助信息的统一视觉基线

GPUI `0.2.2` 没有浏览器式的高级 Input 控件，因此 `RuneTextInput` 直接封装 GPUI 的 `EntityInputHandler`、`ElementInputHandler` 和 `Window::handle_input`。当前登录页、全局搜索、通讯录搜索、会话内搜索、消息编辑器、AI 输入和设置/群组/转发等辅助字段均已切换到实体输入；业务 Enter 行为由页面 action 处理，不再用页面级 `on_key_down` 手工拼接每个字符。


```bash
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets -- -D warnings
bash -n scripts/run-macos-debug.sh
```

## 依赖与平台

界面使用 GPUI 0.2.2，云信 SDK 使用 `nim 10.11.20-beta.5535`。UIKit 与 SDK 分别维护版本号。当前主要开发与验证平台为 macOS，其他平台需要单独验证原生媒体、通知和窗口行为。离线通知补收、真实短信服务、实体窗口和系统输入法交互仍需在接入环境中验证。

## 许可证

本项目采用 MIT 许可证。第三方依赖、SDK 原生运行库及相关品牌标识遵循各自的授权条款。
