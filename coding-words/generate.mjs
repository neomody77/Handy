import { execFileSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import assert from 'node:assert/strict';

const cs = 'streetsidesoftware/cspell-dicts/00bbcc0b9370bfca6fbacf899ab7e8bc4ab18e9f/dictionaries/software-terms/';
const gh = 'github-linguist/linguist/ebda35ed17a8c60935e25f0a9845507b1417e479/';
const notices = [];
function get(path) {
  const url = 'https://raw.githubusercontent.com/' + path;
  const dir = mkdtempSync(join(tmpdir(), 'words-'));
  try {
    const file = join(dir, 'data');
    execFileSync('curl', ['-fsS', '--max-time', '45', '--retry', '2', '-o', file, url]);
    const text = readFileSync(file, 'utf8');
    notices.push(url);
    if (path.endsWith('/LICENSE')) {
      assert.match(text, /Permission is hereby granted/);
      assert.match(text, /THE SOFTWARE IS PROVIDED/);
      notices.push(text);
    }
    return text;
  } finally { rmSync(dir, {recursive:true, force:true}); }
}
const save = (name, data) => writeFileSync(new URL(name, import.meta.url), data + '\n');
const key = word => word.toLowerCase().replace(/[^a-z0-9]/g, '');
const words = new Map();
function add(word) {
  assert.match(word, /^[A-Za-z0-9.+#-]+(?: [A-Za-z0-9.+#-]+){0,2}$/);
  assert(word.length <= 50 && key(word).length >= 3);
  if (!words.has(key(word))) words.set(key(word), word);
}
function manual(text) { text.trim().split(/[|\n]/).forEach(add); }
function select(source, candidates, wanted) {
  const available = new Map(candidates.map(w => [w.toLowerCase(), w]));
  let count = 0;
  for (const spelling of wanted.trim().split(/\s+/)) {
    const raw = available.get(spelling.toLowerCase());
    if (raw) { add(raw === spelling ? raw : spelling); count++; }
  }
  assert(count > 0, source);
  console.log(source, count);
}
function output(name) {
  const list = [...words.values()];
  save(name + '.txt', list.join('\n'));
  save(name + '.json', JSON.stringify({custom_words:list}, null, 2));
  console.log(name, list.length);
}
manual(`Claude Code|Codex|OpenAI|ChatGPT|Anthropic|Gemini|Cursor|Copilot|MCP|LLM|GitHub|TypeScript|JavaScript|React Native|React|Expo|Android|iOS|Xcode|Swift|Kotlin|Gradle|Metro|Hermes|Node.js|Next.js|Vite|Tailwind CSS|Redux|Zustand|WebSocket|GraphQL|PostgreSQL|SQLite|Redis|Docker|Python|Rust|Tauri|Electron|VS Code|GitLab|pnpm|npm|Yarn|Bun|JSON|YAML|HTML|CSS|SQL|API|SDK|CLI|HTTP|HTTPS|OAuth|JWT|SSH|URL|UTF-8|ESLint|Prettier|Vitest|Playwright|Figma|Android Studio|Expo Router|TestFlight|CocoaPods|useState|useEffect|useCallback|useMemo|useRef|JSX|TSX|FastAPI|Supabase|Firebase|Git|Qwen|DeepSeek|macOS|Linux|Bash|Zsh|Cargo|SwiftUI|Jetpack Compose|ADB|Logcat|Homebrew|Kubernetes|Nginx|gRPC|worktree|rebase|cherry-pick|pull request`);
output('core');
manual(`Claude Sonnet|Claude Opus|Claude Haiku|Codex CLI|GitHub Copilot|Gemini CLI|OpenCode|Ollama|Llama|Mistral|Hugging Face|LangChain|LangGraph|LlamaIndex|PyTorch|TensorFlow|NumPy|pandas|Jupyter|RAG|LoRA|Transformer|tokenizer|embeddings|reranker|subagent|tool calling|function calling|context window|system prompt|prompt caching|vector database|Whisper|Handy|ONNX|Core ML|MLX
React Navigation|Reanimated|Gesture Handler|SafeAreaView|ScrollView|FlatList|FlashList|TextInput|Pressable|StyleSheet|ViewModel|AsyncStorage|SecureStore|EAS Build|Expo Go|Expo SDK|Fast Refresh|Flipper|AndroidManifest|UIKit|App Store|Google Play|fastlane|WebView|TurboModules|Fabric|JavaScriptCore|useContext|useReducer|useLayoutEffect|useQuery|useMutation|TanStack Query|React Router|React DOM|Storybook|Chromium|Safari|Firefox|WebKit|Vue.js|Nuxt|Svelte|Angular|Astro|Vercel|Webpack|Rollup|esbuild|Babel|PostCSS|Sass|Radix UI|shadcn|Lucide|Zod|Axios|Express|NestJS|Prisma|Drizzle|Deno|Turborepo|monorepo|Corepack|Jest|Cypress|Detox|Appium|Maestro|Postman|OpenAPI|Swagger|Protobuf|REST API|JSON Schema|JSON-RPC|Server-Sent Events
GitHub Actions|merge conflict|pre-commit|PowerShell|Ubuntu|Windows|WSL|Neovim|IntelliJ IDEA|PyCharm|JetBrains|GoLand|Tokio|Serde|Clippy|Django|Flask|Pydantic|SQLAlchemy|pytest|Spring Boot|JVM|JDK|Golang|MySQL|MariaDB|MongoDB|DynamoDB|Elasticsearch|Kafka|RabbitMQ|Traefik|kubectl|Helm|Terraform|Cloudflare|Tailscale|WireGuard|WebRTC|CDN|TCP|UDP|TLS|CORS|CSRF|UUID|Base64|regex|localhost|Docker Compose|Grafana|Prometheus|OpenTelemetry|Sentry|Datadog|DHCP|SMTP|PyPI|VirtualBox|PostGIS|Jenkins|Selenium|ZooKeeper`);
for (const [name, wanted] of Object.entries({
  'software-tools': `AWS Ansible Bazel Bitbucket Bitwarden Buildkite CUDA CircleCI ClickHouse CockroachDB CouchDB Crashlytics Elasticsearch Hadoop Jenkins Kafka Kibana Kubernetes Logstash minikube OpenSSL Podman PostGIS PyPI RabbitMQ Selenium SonarQube TeamCity VirtualBox Wireshark Zookeeper`,
  networkingTerms: `DNS DHCP DTLS FTP IMAP LDAP NTP SMTP WLAN Mbps RTSP`,
  webServices: `Apigee Codespaces Dependabot Keycloak Mailgun Netlify OpenFGA jsDelivr unpkg`,
})) select(name, get(cs + 'dict/' + name + '.txt').split(/\r?\n/), wanted);
get(cs + 'LICENSE');
// Only unquoted, top-level language names are needed for this selection.
const languages = [...get(gh + 'lib/linguist/languages.yml').matchAll(/^([A-Za-z][A-Za-z0-9.+#-]*):\s*$/gm)].map(m => m[1]);
select('Linguist', languages, `Assembly Bash CMake Clojure Dart Dockerfile Elixir Erlang Fortran Groovy Haskell HCL Java Julia Lua Makefile Markdown Objective-C Perl PHP PowerShell Ruby Scala Solidity TOML XML Zig`);
get(gh + 'LICENSE');
output('extended');
save('NOTICE.txt', notices.join('\n'));
