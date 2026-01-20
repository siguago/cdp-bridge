# CDP Bridge UI 改造计划

## 一、改造目标

将当前单页面的拥挤 UI 改造为清晰的多页面应用，重点解决：
1. 浏览器实例需要专门管理页面和详情页
2. 服务器连接需要专门管理页面（含测试/重连）
3. 配色和视觉层次问题

## 二、信息架构

### 页面结构（Tab 导航）

考虑 420x640 小窗口，采用底部 Tab 导航：

```
┌─────────────────────────────┐
│  CDP Bridge        [设置]   │  ← Header（固定）
├─────────────────────────────┤
│                             │
│        内容区域              │  ← Router View
│                             │
├─────────────────────────────┤
│  [首页] [实例] [服务器]      │  ← TabBar（固定）
└─────────────────────────────┘
```

### 路由设计

| 路由 | 页面 | 功能 |
|------|------|------|
| `/` | HomePage | 状态总览 + 快捷操作 + 活动会话 |
| `/instances` | InstancesPage | 实例列表 + 创建入口 |
| `/instances/:id` | InstanceDetailPage | 实例详情 + 标签页列表 + 操作 |
| `/server` | ServerPage | 连接状态 + 测试/重连 + 配置显示 |

## 三、页面功能设计

### 1. 首页 (HomePage)

**布局：**
```
┌─────────────────────────────┐
│ 状态总览卡片                 │
│ ┌─────────┬───────────────┐ │
│ │Chrome   │  服务器        │ │
│ │● 运行中  │  ● 已连接      │ │
│ │实例名    │  延迟: 45ms   │ │
│ └─────────┴───────────────┘ │
├─────────────────────────────┤
│ 快捷操作                     │
│ [启动/停止]   [连接/断开]    │
├─────────────────────────────┤
│ 活动会话 (3)                 │
│ ┌─────────────────────────┐ │
│ │ 会话1: xxx.com          │ │
│ │ 会话2: yyy.com          │ │
│ └─────────────────────────┘ │
└─────────────────────────────┘
```

**功能：**
- 一眼看清整体状态
- 一键启停 Chrome / 连接服务器
- 查看当前活动会话

### 2. 实例管理页 (InstancesPage)

**布局：**
```
┌─────────────────────────────┐
│ Chrome 实例              [+] │
├─────────────────────────────┤
│ ┌─────────────────────────┐ │
│ │ ● 默认实例      [运行中] │ │
│ │   端口: 9222  [活动]     │ │
│ │   [停止]  [设为活动]     │ │
│ └─────────────────────────┘ │
│ ┌─────────────────────────┐ │
│ │ ○ 测试实例      [已停止] │ │
│ │   端口: 9223             │ │
│ │   [启动]  [设为活动]     │ │
│ └─────────────────────────┘ │
└─────────────────────────────┘
```

**功能：**
- 实例列表，显示状态、端口、活动标记
- 快速启动/停止
- 点击进入详情页
- 右上角 + 创建新实例

### 3. 实例详情页 (InstanceDetailPage)

**布局：**
```
┌─────────────────────────────┐
│ ← 返回    默认实例    [编辑] │
├─────────────────────────────┤
│ 状态: ● 运行中               │
│ 端口: 9222                   │
│ 数据目录: ~/.chrome-xxx      │
├─────────────────────────────┤
│ 设置                         │
│ ┌─────────────────────────┐ │
│ │ 应用启动时自动开启  [ON] │ │
│ │ 设为默认实例       [OFF] │ │
│ └─────────────────────────┘ │
├─────────────────────────────┤
│ 打开的标签页 (5)             │
│ ┌─────────────────────────┐ │
│ │ 🌐 douyin.com - 首页    │ │
│ │ 🌐 doubao.com - AI助手  │ │
│ └─────────────────────────┘ │
├─────────────────────────────┤
│     [    停止实例    ]       │
│     [    删除实例    ]       │
└─────────────────────────────┘
```

**功能：**
- 完整实例信息
- 自启动/默认实例开关
- 标签页列表（运行时）
- 启动/停止/删除操作

### 4. 服务器页 (ServerPage)

**布局：**
```
┌─────────────────────────────┐
│ 服务器连接                   │
├─────────────────────────────┤
│     ┌───────────────┐       │
│     │   ╭─────╮     │       │
│     │   │  🔗  │     │       │
│     │   ╰─────╯     │       │
│     │   已连接       │       │
│     │ wss://xxx.com │       │
│     │               │       │
│     │ 延迟: 45ms    │       │
│     │ ID: abc123    │       │
│     └───────────────┘       │
├─────────────────────────────┤
│     [   测试连接   ]         │
│     [   断开连接   ]         │
├─────────────────────────────┤
│ 连接信息                     │
│ 服务器: wss://xxx.com        │
│ 认证: ********               │
│ 客户端: My-Computer          │
└─────────────────────────────┘
```

**功能：**
- 大号连接状态展示（视觉焦点）
- 测试连接按钮（新增 Tauri 命令）
- 连接/断开/重连操作
- 显示当前配置信息

## 四、视觉设计

### 配色方案（深色主题）

采用 **青色 (Cyan)** 为主色调，现代科技感：

```css
/* 主色 */
--primary: #06b6d4;        /* cyan-500 */
--primary-hover: #0891b2;  /* cyan-600 */

/* 背景 */
--bg-base: #0f172a;        /* slate-900 深色底 */
--bg-card: #1e293b;        /* slate-800 卡片 */
--bg-elevated: #334155;    /* slate-700 浮层 */

/* 文字 */
--text-primary: #f8fafc;   /* 主文字 */
--text-secondary: #94a3b8; /* 次要文字 */
--text-muted: #64748b;     /* 弱化文字 */

/* 状态色 */
--status-running: #22c55e; /* green-500 */
--status-stopped: #64748b; /* slate-500 */
--status-error: #ef4444;   /* red-500 */
--status-connecting: #f59e0b; /* amber-500 */
```

### 设计原则

1. **状态优先** - 运行状态始终突出显示
2. **卡片分组** - 相关内容用卡片聚合
3. **大触控区** - 按钮最小 44px 高度
4. **呼吸感** - 适当留白，不拥挤

## 五、组件清单

### 新建组件

| 组件 | 路径 | 用途 |
|------|------|------|
| `TabBar.vue` | `components/navigation/` | 底部导航栏 |
| `StatusBadge.vue` | `components/common/` | 状态徽章（运行/停止/错误） |
| `InstanceCard.vue` | `components/instances/` | 实例列表项 |
| `InstanceForm.vue` | `components/instances/` | 创建/编辑实例表单 |
| `TabItem.vue` | `components/instances/` | 标签页列表项 |
| `ConnectionCard.vue` | `components/server/` | 连接状态大卡片 |
| `EmptyState.vue` | `components/common/` | 空状态占位 |
| `ActionButton.vue` | `components/common/` | 操作按钮（统一样式） |

### 新建页面

| 页面 | 路径 |
|------|------|
| `HomePage.vue` | `views/` |
| `InstancesPage.vue` | `views/` |
| `InstanceDetailPage.vue` | `views/` |
| `ServerPage.vue` | `views/` |

### 修改文件

| 文件 | 改动 |
|------|------|
| `main.ts` | 添加 vue-router |
| `App.vue` | 改为 RouterView + TabBar 布局 |
| `main.css` | 添加设计变量 + 深色主题样式 |
| `SettingsModal.vue` | 重组分区 + 视觉优化 |

### 删除文件

| 文件 | 原因 |
|------|------|
| `Dashboard.vue` | 被新页面替代 |
| `InstanceManager.vue` | 拆分为 InstancesPage + InstanceCard |

## 六、后端改动

### 新增 Tauri 命令

```rust
// 测试服务器连接（不实际连接，只验证可达性）
#[tauri::command]
pub async fn test_tunnel_connection(
    server_url: String,
    auth_key: String,
) -> Result<TestResult, AppError>

struct TestResult {
    success: bool,
    latency_ms: Option<u64>,
    error: Option<String>,
}
```

位置：`src-tauri/src/commands.rs`

## 七、实现步骤

### Phase 1: 基础架构
- [ ] 安装 vue-router
- [ ] 创建 `router/index.ts` 路由配置
- [ ] 修改 `App.vue` 为路由容器
- [ ] 创建 `TabBar.vue` 底部导航
- [ ] 创建 4 个空页面壳

### Phase 2: 设计系统
- [ ] 更新 `main.css` 添加设计变量
- [ ] 创建 `StatusBadge.vue` 状态徽章
- [ ] 创建 `ActionButton.vue` 按钮
- [ ] 创建 `EmptyState.vue` 空状态

### Phase 3: 首页
- [ ] 实现 `HomePage.vue`
- [ ] 复用/简化 `StatusCard.vue`
- [ ] 复用 `SessionList.vue`
- [ ] 添加快捷操作按钮

### Phase 4: 实例管理
- [ ] 创建 `InstanceCard.vue`
- [ ] 实现 `InstancesPage.vue`
- [ ] 创建 `InstanceForm.vue` 表单
- [ ] 实现 `InstanceDetailPage.vue`
- [ ] 创建 `TabItem.vue` 标签页项

### Phase 5: 服务器页
- [ ] 创建 `ConnectionCard.vue`
- [ ] 实现 `ServerPage.vue`
- [ ] 添加后端测试连接命令
- [ ] 集成测试/重连功能

### Phase 6: 收尾
- [ ] 优化 `SettingsModal.vue`
- [ ] 添加过渡动画
- [ ] 清理旧文件
- [ ] 整体测试

## 八、关键文件路径

```
cdp-bridge/
├── src/
│   ├── main.ts                    # 修改：添加 router
│   ├── App.vue                    # 修改：RouterView + TabBar
│   ├── router/
│   │   └── index.ts               # 新建
│   ├── views/
│   │   ├── HomePage.vue           # 新建
│   │   ├── InstancesPage.vue      # 新建
│   │   ├── InstanceDetailPage.vue # 新建
│   │   ├── ServerPage.vue         # 新建
│   │   └── Dashboard.vue          # 删除
│   ├── components/
│   │   ├── navigation/
│   │   │   └── TabBar.vue         # 新建
│   │   ├── common/
│   │   │   ├── StatusBadge.vue    # 新建
│   │   │   ├── ActionButton.vue   # 新建
│   │   │   └── EmptyState.vue     # 新建
│   │   ├── instances/
│   │   │   ├── InstanceCard.vue   # 新建
│   │   │   ├── InstanceForm.vue   # 新建
│   │   │   └── TabItem.vue        # 新建
│   │   ├── server/
│   │   │   └── ConnectionCard.vue # 新建
│   │   ├── SettingsModal.vue      # 修改
│   │   └── InstanceManager.vue    # 删除
│   └── assets/
│       └── main.css               # 修改：设计变量
├── src-tauri/src/
│   └── commands.rs                # 修改：添加 test_tunnel_connection
└── package.json                   # 修改：添加 vue-router
```

## 九、验证方式

1. **功能验证**
   - 启动应用，Tab 导航正常切换
   - 创建/编辑/删除实例正常
   - 实例详情页显示标签页列表
   - 服务器测试连接返回结果
   - 连接/断开/重连工作正常

2. **视觉验证**
   - 深色主题配色统一
   - 状态颜色清晰可辨
   - 按钮大小适合点击
   - 页面不拥挤，有呼吸感

3. **构建验证**
   ```bash
   cd cdp-bridge
   pnpm install
   pnpm tauri dev
   ```
