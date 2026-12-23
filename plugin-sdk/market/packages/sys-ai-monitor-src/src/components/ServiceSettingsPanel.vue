<script setup lang="ts">
import { computed, shallowRef } from "vue";
import { validateSettings } from "../lib/settings";
import { formatTime } from "../lib/format";
import type { AiSnapshot, AppSettings } from "../types";

const model = defineModel<AppSettings>({ required: true });

const props = defineProps<{
  ai: AiSnapshot | null;
  saving: boolean;
  detecting: boolean;
  detectionMessage: string;
}>();

const emit = defineEmits<{
  save: [];
  detect: [command: string];
}>();

const showDeepSeekKey = shallowRef(false);
const showOpenCodeKey = shallowRef(false);
const issues = computed(() => validateSettings(model.value));

function optionalNumber(event: Event): number | null {
  const value = (event.target as HTMLInputElement).value.trim();
  if (!value) return null;
  const parsed = Number(value);
  return Number.isFinite(parsed) ? parsed : null;
}

function setDeepSeekNumber(field: "minimumBalance" | "monthlyBudget", event: Event) {
  model.value.deepseek[field] = optionalNumber(event);
}

function save() {
  if (!issues.value.length) emit("save");
}

function detect() {
  emit("detect", model.value.antigravity.command);
}

function providerStatusText(source: "deepseek" | "opencode" | "antigravity"): string {
  const provider = props.ai?.[source];
  if (!provider) return "尚未检测";
  if (provider.state === "connected") {
    return provider.updatedAtMs ? "已连接 · " + formatTime(provider.updatedAtMs) : "已连接";
  }
  return provider.message || "尚未连接";
}
</script>

<template>
  <section class="settings-page" aria-labelledby="settings-title">
    <header class="settings-head">
      <div>
        <p class="eyebrow">SERVICE CONNECTIONS</p>
        <h2 id="settings-title">AI 服务配置</h2>
        <p class="head-copy">
          API Key 仅保存在 Kitova 插件本地存储，并通过原生 sidecar 直接请求对应官方接口。
        </p>
      </div>
      <button class="primary-button" type="button" :disabled="saving || issues.length > 0" @click="save">
        {{ saving ? "保存并测试中…" : "保存并测试" }}
      </button>
    </header>

    <div v-if="issues.length" class="issue-banner" role="alert">
      <strong>请先修正配置</strong>
      <span>{{ issues.join("；") }}</span>
    </div>

    <div class="settings-grid">
      <article class="settings-card deepseek-card">
        <header class="card-head">
          <div class="service-mark">DS</div>
          <div>
            <h3>DeepSeek API</h3>
            <p>余额接口</p>
          </div>
          <label class="switch">
            <input v-model="model.deepseek.enabled" type="checkbox" />
            <span aria-hidden="true" />
            <em>{{ model.deepseek.enabled ? "启用" : "停用" }}</em>
          </label>
        </header>

        <div class="status-line">
          <span class="status-dot" :class="{ online: ai?.deepseek.state === 'connected' }" />
          {{ providerStatusText("deepseek") }}
        </div>

        <label class="field">
          <span>API Key</span>
          <div class="secret-field">
            <input
              v-model="model.deepseek.apiKey"
              :type="showDeepSeekKey ? 'text' : 'password'"
              autocomplete="off"
              placeholder="sk-..."
            />
            <button type="button" @click="showDeepSeekKey = !showDeepSeekKey">
              {{ showDeepSeekKey ? "隐藏" : "显示" }}
            </button>
          </div>
          <small>权限只需账户余额读取；不要使用包含其他业务权限的长期主密钥。</small>
        </label>

        <div class="field-pair">
          <label class="field">
            <span>余额提醒线</span>
            <input
              :value="model.deepseek.minimumBalance ?? ''"
              type="number"
              min="0"
              step="0.01"
              placeholder="可选"
              @input="(event) => setDeepSeekNumber('minimumBalance', event)"
            />
            <small>低于该值时卡片显示“余额偏低”。</small>
          </label>
          <label class="field">
            <span>月度预算</span>
            <input
              :value="model.deepseek.monthlyBudget ?? ''"
              type="number"
              min="0.01"
              step="0.01"
              placeholder="可选"
              @input="(event) => setDeepSeekNumber('monthlyBudget', event)"
            />
            <small>仅用于显示“余额 / 月预算”，不代表官方消费数据。</small>
          </label>
        </div>
      </article>

      <article class="settings-card opencode-card">
        <header class="card-head">
          <div class="service-mark">OC</div>
          <div>
            <h3>OpenCode Go</h3>
            <p>5 小时 / 周 / 月配额</p>
          </div>
          <label class="switch">
            <input v-model="model.opencode.enabled" type="checkbox" />
            <span aria-hidden="true" />
            <em>{{ model.opencode.enabled ? "启用" : "停用" }}</em>
          </label>
        </header>

        <div class="status-line">
          <span class="status-dot" :class="{ online: ai?.opencode.state === 'connected' }" />
          {{ providerStatusText("opencode") }}
        </div>

        <label class="field">
          <span>Console API Key</span>
          <div class="secret-field">
            <input
              v-model="model.opencode.apiKey"
              :type="showOpenCodeKey ? 'text' : 'password'"
              autocomplete="off"
              placeholder="oc_sk_..."
            />
            <button type="button" @click="showOpenCodeKey = !showOpenCodeKey">
              {{ showOpenCodeKey ? "隐藏" : "显示" }}
            </button>
          </div>
          <small>使用拥有 Usage Read 权限的个人或服务账户 Key。</small>
        </label>

        <label class="field">
          <span>套餐</span>
          <select v-model="model.opencode.plan">
            <option value="go">Go · US$10/月</option>
            <option value="go-plus">Go Plus · US$40/月</option>
            <option value="go-teams">Go Teams · US$20/成员/月</option>
          </select>
          <small>套餐名称只用于展示，实时额度直接读取官方 usage 接口。</small>
        </label>

        <div class="endpoint-note">
          <code>GET /inference/go/v1/usage</code>
          <span>Bearer 鉴权</span>
        </div>
      </article>

      <article class="settings-card antigravity-card">
        <header class="card-head">
          <div class="service-mark">AG</div>
          <div>
            <h3>Gemini Anti-gravity</h3>
            <p>官方 agy CLI 配额</p>
          </div>
          <label class="switch">
            <input v-model="model.antigravity.enabled" type="checkbox" />
            <span aria-hidden="true" />
            <em>{{ model.antigravity.enabled ? "启用" : "停用" }}</em>
          </label>
        </header>

        <div class="status-line">
          <span class="status-dot" :class="{ online: ai?.antigravity.state === 'connected' }" />
          {{ providerStatusText("antigravity") }}
        </div>

        <label class="field">
          <span>agy 可执行路径</span>
          <div class="path-field">
            <input
              v-model="model.antigravity.command"
              type="text"
              spellcheck="false"
              placeholder="留空自动检测 PATH 中的 agy"
            />
            <button type="button" :disabled="detecting" @click="detect">
              {{ detecting ? "检测中…" : "检测 CLI" }}
            </button>
          </div>
          <small v-if="detectionMessage">{{ detectionMessage }}</small>
          <small v-else>需要 Antigravity CLI v1.5.22+，并已通过 CLI 完成登录。</small>
        </label>

        <div class="command-card">
          <span>只读命令</span>
          <code>agy usage --json</code>
        </div>

        <div class="privacy-note">
          <strong>不会读取对话内容</strong>
          <span>插件只执行 usage 命令并解析模型组、剩余百分比和重置时间。</span>
        </div>
      </article>
    </div>

    <article class="common-card">
      <div>
        <h3>采样与局域网</h3>
        <p>硬件数据始终在本机采集；开启手机访问前不会监听任何网络端口。</p>
      </div>
      <label class="field compact">
        <span>刷新间隔</span>
        <select v-model.number="model.refreshIntervalSeconds">
          <option :value="1">1 秒</option>
          <option :value="2">2 秒</option>
          <option :value="5">5 秒</option>
          <option :value="10">10 秒</option>
        </select>
      </label>
      <label class="field compact">
        <span>手机访问端口</span>
        <input v-model.number="model.lanPort" type="number" min="1024" max="65535" step="1" />
      </label>
    </article>

    <article class="common-card weather-card">
      <div>
        <h3>桌面副屏天气</h3>
        <p>天气通过 sidecar 后台缓存获取，留空城市则自动按当前网络 IP 定位。</p>
      </div>
      <label class="field compact">
        <span>天气显示</span>
        <select v-model="model.weather.enabled">
          <option :value="true">开启</option>
          <option :value="false">关闭</option>
        </select>
      </label>
      <label class="field compact">
        <span>城市（可选）</span>
        <input
          v-model="model.weather.city"
          type="text"
          placeholder="留空自动定位（如：上海）"
        />
      </label>
    </article>
  </section>
</template>

<style scoped>
.settings-page {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
}

.settings-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: var(--kt-space-5);
}

.eyebrow {
  margin: 0 0 2px;
  color: var(--kt-text-muted);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
  letter-spacing: 0.08em;
}

.settings-head h2 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-xl);
  font-weight: 700;
  letter-spacing: -0.02em;
}

.head-copy {
  max-inline-size: 680px;
  margin: 6px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-sm);
  line-height: 1.55;
}

.primary-button,
.secret-field button,
.path-field button {
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  font: inherit;
  cursor: pointer;
}

.primary-button {
  min-inline-size: 132px;
  block-size: 36px;
  padding: 0 var(--kt-space-4);
  color: var(--kt-accent-contrast);
  background: var(--kt-accent);
  border-color: var(--kt-accent);
  font-size: var(--kt-fs-sm);
  font-weight: 650;
}

.primary-button:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.issue-banner {
  display: flex;
  align-items: center;
  gap: var(--kt-space-2);
  padding: 9px var(--kt-space-3);
  color: var(--kt-warning);
  background: var(--kt-warning-soft);
  border: 1px solid color-mix(in srgb, var(--kt-warning) 30%, var(--kt-border));
  border-radius: var(--kt-radius-md);
  font-size: var(--kt-fs-sm);
}

.settings-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: var(--kt-space-3);
}

.settings-card,
.common-card {
  display: flex;
  flex-direction: column;
  gap: var(--kt-space-4);
  padding: var(--kt-space-5);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-xl);
  box-shadow: var(--kt-shadow-card);
}

.settings-card {
  min-inline-size: 0;
}

.deepseek-card {
  --service-color: #2f83e6;
}

.opencode-card {
  --service-color: #9366ee;
}

.antigravity-card {
  --service-color: #7569ed;
}

.card-head {
  display: flex;
  align-items: center;
  gap: var(--kt-space-3);
}

.service-mark {
  inline-size: 38px;
  block-size: 38px;
  flex: 0 0 auto;
  display: grid;
  place-items: center;
  color: var(--service-color);
  background: color-mix(in srgb, var(--service-color) 10%, var(--kt-surface));
  border: 1px solid color-mix(in srgb, var(--service-color) 24%, var(--kt-border));
  border-radius: var(--kt-radius-lg);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-sm);
  font-weight: 800;
}

.card-head > div:nth-child(2) {
  min-inline-size: 0;
  flex: 1;
}

.card-head h3,
.common-card h3 {
  margin: 0;
  color: var(--kt-text);
  font-size: var(--kt-fs-md);
  font-weight: 700;
}

.card-head p,
.common-card p {
  margin: 2px 0 0;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.switch {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  cursor: pointer;
}

.switch input {
  position: absolute;
  opacity: 0;
  pointer-events: none;
}

.switch span {
  position: relative;
  inline-size: 30px;
  block-size: 17px;
  background: var(--kt-border);
  border-radius: var(--kt-radius-full);
}

.switch span::after {
  content: "";
  position: absolute;
  inset-block-start: 2px;
  inset-inline-start: 2px;
  inline-size: 13px;
  block-size: 13px;
  background: var(--kt-surface);
  border-radius: 50%;
  box-shadow: 0 1px 3px rgb(0 0 0 / 18%);
  transition: transform var(--kt-dur-fast) var(--kt-ease);
}

.switch input:checked + span {
  background: var(--service-color);
}

.switch input:checked + span::after {
  transform: translateX(13px);
}

.switch em {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  font-style: normal;
}

.status-line {
  display: flex;
  align-items: center;
  gap: 6px;
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.status-dot {
  inline-size: 7px;
  block-size: 7px;
  border-radius: 50%;
  background: var(--kt-text-muted);
}

.status-dot.online {
  background: var(--kt-success);
  box-shadow: 0 0 0 3px color-mix(in srgb, var(--kt-success) 14%, transparent);
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.field > span {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
  font-weight: 600;
}

.field input,
.field select {
  inline-size: 100%;
  min-inline-size: 0;
  block-size: 34px;
  padding: 0 10px;
  color: var(--kt-text);
  background: var(--kt-surface);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-md);
  outline: none;
  font: inherit;
  font-size: var(--kt-fs-sm);
}

.field input:focus,
.field select:focus,
.secret-field button:focus-visible,
.path-field button:focus-visible,
.primary-button:focus-visible {
  border-color: var(--kt-accent);
  outline: 2px solid color-mix(in srgb, var(--kt-accent) 22%, transparent);
  outline-offset: 1px;
}

.field small {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.45;
}

.field-pair {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: var(--kt-space-3);
}

.secret-field,
.path-field {
  display: flex;
  gap: 6px;
}

.secret-field input,
.path-field input {
  flex: 1;
}

.secret-field button,
.path-field button {
  flex: 0 0 auto;
  padding: 0 10px;
  color: var(--kt-text-muted);
  background: var(--kt-surface-subtle);
  font-size: var(--kt-fs-xs);
}

.path-field button {
  color: var(--kt-accent);
}

.secret-field button:disabled,
.path-field button:disabled {
  opacity: 0.55;
  cursor: wait;
}

.endpoint-note,
.command-card,
.privacy-note {
  padding: var(--kt-space-3);
  background: var(--kt-surface-subtle);
  border: 1px solid var(--kt-border);
  border-radius: var(--kt-radius-lg);
}

.endpoint-note,
.command-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--kt-space-2);
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
}

.endpoint-note code,
.command-card code {
  color: var(--kt-text);
  font-family: var(--kt-font-mono);
  font-size: var(--kt-fs-xs);
}

.privacy-note {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.privacy-note strong {
  color: var(--kt-text);
  font-size: var(--kt-fs-sm);
}

.privacy-note span {
  color: var(--kt-text-muted);
  font-size: var(--kt-fs-xs);
  line-height: 1.5;
}

.common-card {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 150px 170px;
  align-items: end;
  gap: var(--kt-space-4);
}

.field.compact {
  gap: 4px;
}

@media (max-width: 1180px) {
  .settings-grid {
    grid-template-columns: 1fr;
  }
}

@media (max-width: 760px) {
  .settings-head {
    flex-direction: column;
  }

  .common-card {
    grid-template-columns: 1fr;
  }
}
</style>
