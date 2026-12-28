# 国内订阅监控

## 开始使用

PulseBar 0.3.0 支持按需添加以下订阅。默认不启用。验证使用本地桩和模拟响应，未对六家真实账号逐一联调。可按 [macOS 安装说明](../TRY.md) 使用独立配置。配置隔离不会隔离官方 CLI 的登录状态或系统凭据库。

1. 菜单栏单击打开主页，齿轮 → 通用 → AI 账号 → 添加 → 订阅，选择服务和版本。输入唯一显示名，设置可选的剩余百分比提醒。新账号在保存前仅点「预览额度」才会查询。
2. GLM、MiniMax、Kimi 输入订阅密钥。MiniMax 新套餐选 M / Token，旧接口分别选择旧版 Token 或旧版 Coding。Kimi 有明确旧周套餐才选旧版。每个密钥独立建账号。
3. 百炼（BL）与方舟（Ark）使用本机可信 PATH 中已授权的官方 bl 或 arkcli，先在终端确认对应命令能正常返回 JSON。客户端不代办登录。可填写已存在的 CLI 身份名称。百炼使用 [--config](https://github.com/modelstudioai/cli/blob/69a899146aa3089bcf399953cc527ef7f6772957/packages/cli/README.md#L274)，方舟使用 [--profile](https://github.com/volcengine/ark-cli/blob/60fd9e360320eb4d82f389cd1507dfc85102138e/skills/arkcli-config/SKILL.md#L52)。留空共用各自 CLI 当前身份，改昵称不会切换账号。相同套餐和相同身份名仅允许添加一次，留空和显式名称指向同一登录时无法自动识别，请只选一种方式。系统凭据库仅保管手填密钥，删除条目保留既有凭据。PULSEBAR_HOME 仅隔离配置，不隔离系统凭据库和官方 CLI 身份。
4. 保存后概览显示剩余，横杠表示没有该窗口。悬停看已用和本地重置时间。详情固定任意现有窗口，在菜单栏设置调整顺序。告警按账号和窗口触发，恢复后再提醒。通用页可编辑、暂停或删除。
5. 在解压目录运行 `./pulsebar status` 或 `./pulsebar status --json`。ID 为 plan/显示名，subscription 内 five_hour、seven_day 和 additional 共用面板数据模型。重置为 Unix 秒，1mo 表示月，不按 30 天计算。无数据、错误和过期不补零。

默认每 60 秒刷新，手动请求间隔至少 30 秒。失败指数退避，限流尊重 Retry-After 秒值。CLI 一次总时限 10 秒，每次标准输出上限 1 MiB，团队最多读取 20 页、每页 50 席；分页截断或重复不返回部分合计。HTTP 超时 8 秒，固定 HTTPS 目标，不跟随重定向。配置只存引用，不要把密钥填进显示名、URL 或 TOML。

## 腾讯云 Coding Plan · 实验性

1. 在可信的 Python 3 环境提供官方 tccli 和腾讯云 SDK。验证版本为 tccli 3.1.229.1、tencentcloud-sdk-python 3.1.234。在该环境终端以 `python3 -I -c "import tccli, tencentcloud.common.common_client"` 检查可用性，再从同一终端启动 PulseBar。Windows 查找 python.exe。Finder 的 PATH 可能不同。
2. 由云管理员为正确账号准备仅允许 hunyuan:DescribePkg 的短期 STS 授权，并由本人在官方 tccli 中准备已授权的命名 profile。必须包含临时令牌。不要提供主账号密钥、长期密钥、Cookie 或模型调用 Key。应用无法检查 IAM 策略，最小授权由管理员保障。
3. 添加 → 订阅 → 腾讯云。CLI 身份名称填写 profile 名，必须以 ASCII 字母或数字开头，仅允许字母、数字、下划线和短横线，最多 64 字符。腾讯云不接受 default。点击预览核对结果，再保存。令牌到期后需在官方工具更新。PulseBar 不登录、不续期、不切换身份。
4. 仅查询混元 DescribePkg，地域 ap-guangzhou，版本 2023-09-01，POST 空对象。程序按请求数 Used / Total 计算，缺少计数才采用 UsagePercent。无时区的日期按中国标准时间解释。各周期使用自己 EndTime，套餐 EndTime 只用于过期过滤。Token Plan 不参与。多份有效套餐按资源标识摘要分开，无法可靠区分时拒绝合并。

### 为什么标为实验性

[CAM 权限表](https://cloud.tencent.com/document/product/598/97722) 与 [审计事件表](https://cloud.tencent.com/document/product/629/97728) 列出该操作，不能证明所有账号可通过公网调用。[HUD 请求](https://github.com/tonakic/tencent-coding-plan-hud/blob/36466a7b9e58c5c1baeeb0d7d90ba64b54908d45/src/api.ts#L93-L173) 使用正式 API 域名和 TC3 签名，直接选首项，未发现该项目配套自动化测试。[QuotaRadar 说明](https://github.com/Asklear/QuotaRadar/blob/d8d020b0dd4055c5c3defc8dc7b404fc9a132fbc/docs/providers.md)、[实现](https://github.com/Asklear/QuotaRadar/blob/d8d020b0dd4055c5c3defc8dc7b404fc9a132fbc/apps/desktop-tauri/src-tauri/src/providers/tencent_cloud_coding_plan.rs#L222-L234) 和 [样例](https://github.com/Asklear/QuotaRadar/blob/d8d020b0dd4055c5c3defc8dc7b404fc9a132fbc/apps/desktop-tauri/src-tauri/src/providers/tencent_cloud_coding_plan_tests.rs#L96) 是控制台 CAPI 会话路径。本项目只参考字段，未移植该认证路径。

[tccli 命令注册](https://github.com/TencentCloud/tencentcloud-cli/blob/81dcedcf7cebc65475b8d8054997b40426e1506e/tccli/command.py#L176-L193) 依赖服务清单，所核混元清单没有 DescribePkg。使用固定的隔离 Python 子进程调用 [官方 CLI profile 解析器](https://github.com/TencentCloud/tencentcloud-cli/blob/81dcedcf7cebc65475b8d8054997b40426e1506e/tccli/action_caller.py#L168-L204) 和 [SDK CommonClient](https://github.com/TencentCloud/tencentcloud-sdk-python/blob/1d25bf22f86d8d32be4150aa225864e977c5959c/tencentcloud/common/common_client.py)，仅签名发送到指定主机，拒绝重定向。CLI 内部解析接口可能随版本变更。未使用真实身份请求公网，若云端返回操作不可用或未授权，不能据此认定套餐不存在。无控制台降级。

## 协议依据

按下列公开字段独立实现。上游只作协议和测试样例参考，不分发其代码，不调用监控软件。下列百分比均以 **已用** 归一化，再计算剩余。缺窗不推算。

* 智谱 [官方脚本](https://github.com/zai-org/zai-coding-plugins/blob/0446d0bb0bc537d97d3ab3664c4b8b9c4a0e1254/plugins/glm-plan-usage/skills/usage-query-skill/scripts/query-usage.mjs#L48-L120)、[解析](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/src/shared/providers/zai/limits.js#L42-L68)、[样例](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/tests/shared/zaiLimits.test.js#L42-L100)。国内站仅 GET quota/limit，Authorization 原始 key。TOKENS_LIMIT 和 CREDIT_LIMIT 按 unit/number 解释，3 小时、6 周、1 天、5 分钟，percentage 已用。TIME_LIMIT 单列 MCP，1 分钟占位符不推测月重置。
* MiniMax [FAQ](https://platform.minimax.cn/docs/m-plan/faq)、[官方响应](https://platform.minimax.cn/docs/m-plan/usage-rules)、[旧 Token 样例](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/tests/shared/minimaxLimits.test.js#L116-L175)、[旧 Coding 字段](https://github.com/steipete/CodexBar/blob/4fe80b9893462a85ea3a472f76afdcba2d913a27/Sources/CodexBarCore/Providers/MiniMax/MiniMaxModelRemains.swift#L8)、[样例](https://github.com/steipete/CodexBar/blob/4fe80b9893462a85ea3a472f76afdcba2d913a27/Tests/CodexBarTests/MiniMaxProviderTests.swift#L568-L592)。M/Token 的 general 池 used_percent 为已用，状态 3 无此限制。旧 Token remaining_percent 为剩余，旧 Coding usage_count 也是剩余，按模型分开。新旧域名单独选择，禁止自动切域。
* Kimi [权益](https://www.kimi.com/help/kimi-code/benefits)、[官方 CLI](https://github.com/MoonshotAI/kimi-cli/blob/9ab1286b8fe4e6bcd116949a27ce5e0ac3389c82/src/kimi_cli/ui/shell/usage.py#L83-L180)、[样例](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/tests/shared/kimiLimits.test.js#L100-L110)。仅 Bearer GET /coding/v1/usages。老 CLI 默认 usage 为周，新套餐只有滚动 5h 和会员月共享，默认把未注明周期的 usage 保留为汇总，明确选旧版 Kimi 时按旧协议显示为周。加油包为单独付费权益，不并入订阅，不抓网页会员或余额。
* 方舟 [官方协议及响应](https://github.com/volcengine/ark-cli/blob/60fd9e360320eb4d82f389cd1507dfc85102138e/skills/arkcli-usage/references/arkcli-usage-plan.md#L78-L147)、[OpenAPI](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/src/shared/providers/volcengine/limits.js#L16-L17)、[CLI 解析](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/src/shared/providers/volcengine/arkcli.js#L158-L188)。GetCodingPlanUsage 和 GetAFPUsage 通过 arkcli usage plan 查询个人版。periods.percent 已用，reset_at 为窗口重置。不导入云密钥，不做模型探测。
* 百炼 [命令](https://help.aliyun.com/zh/model-studio/cli/usage-quota)、[Coding](https://github.com/modelstudioai/cli/blob/69a899146aa3089bcf399953cc527ef7f6772957/packages/commands/src/commands/usage/coding-plan.ts)、[个人 Token](https://github.com/modelstudioai/cli/blob/69a899146aa3089bcf399953cc527ef7f6772957/packages/commands/src/commands/usage/token-plan.ts)、[官方 JSON 样例](https://github.com/modelstudioai/cli/blob/69a899146aa3089bcf399953cc527ef7f6772957/packages/commands/tests/output/usage-output.test.ts#L141-L205)、[团队](https://github.com/modelstudioai/cli/blob/69a899146aa3089bcf399953cc527ef7f6772957/packages/commands/src/commands/token-plan/list-seats.ts)、[席位校验](https://github.com/Javis603/token-monitor/blob/6eb5039fe2655d516d0cf5d761e9f43374273f41/src/shared/providers/alibaba/cli.js#L160-L192)。个人走 bl usage coding-plan / token-plan --output json，比例乘 100。团队走 bl token-plan list-seats，只汇总有效 NORMAL 席位当前周期 CREDITS。个人需要 Console 授权，团队需要 OpenAPI 读权限。
