import { Channel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import type { WorkTask } from "../types/workbench";
import { backgroundRequest, invoke } from "./backendRequest";
export { backgroundRequest } from "./backendRequest";

export interface DatabaseHealth {
  path: string;
  schemaVersion: number;
}

export interface BackgroundTaskStatus {
  id: string;
  name: string;
  running: boolean;
  startedAt?: string | null;
  finishedAt?: string | null;
  lastSuccessAt?: string | null;
  durationMs: number;
  errorMessage: string;
}

export async function listBackgroundTaskStatus(): Promise<BackgroundTaskStatus[]> {
  return invoke<BackgroundTaskStatus[]>("list_sync_status");
}

export interface GpuPerformance {
  index: number;
  kind: "integrated" | "discrete" | "other";
  name: string;
  usagePercent: number | null;
  temperatureCelsius: number | null;
  dedicatedUsedBytes: number | null;
  dedicatedTotalBytes: number | null;
  sharedUsedBytes: number | null;
  sharedTotalBytes: number | null;
}

export interface SystemPerformanceSnapshot {
  available: boolean;
  capturedAt: string;
  cpuUsagePercent: number | null;
  cpuFrequencyMhz: number | null;
  memoryUsagePercent: number | null;
  memoryUsedBytes: number | null;
  memoryTotalBytes: number | null;
  memoryAvailableBytes: number | null;
  diskUsagePercent: number | null;
  diskReadBytesPerSecond: number | null;
  diskWriteBytesPerSecond: number | null;
  networkDownloadBytesPerSecond: number | null;
  networkUploadBytesPerSecond: number | null;
  gpus: GpuPerformance[];
  message: string;
}

export interface MemoryOptimizationResult {
  success: boolean;
  beforeBytes: number | null;
  afterBytes: number | null;
  releasedBytes: number;
  message: string;
}

export interface BackupEntry {
  path: string;
  fileName: string;
  kind: "daily" | "manual" | "export" | "pre-restore" | "migration";
  createdAt: string;
  sizeBytes: number;
}

export interface BackupStatus {
  databasePath: string;
  backupDirectory: string;
  backups: BackupEntry[];
}

export type TrayIconStyle = "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H";

export interface UpdateStatus {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  publishedAt: string;
  releaseUrl: string;
  installerUrl: string;
  portableUrl: string;
  checkedAt: string;
  message: string;
}

export interface QuickCapture {
  id: string;
  kind: "note" | "idea" | "url" | "task";
  content: string;
  sourceUrl: string;
  status: "inbox" | "archived" | "routed";
  createdAt: string;
  updatedAt: string;
}

export interface DailyCheckin {
  date: string;
  energy?: number;
  mood: string;
  exerciseMinutes: number;
  note: string;
  createdAt: string;
  updatedAt: string;
}

export interface CodexScanSummary {
  filesScanned: number;
  normalFilesScanned: number;
  archivedFilesScanned: number;
  conversationsImported: number;
  tokenEventsImported: number;
  messagesImported: number;
  filesUnchanged: number;
  archivedConversationsImported: number;
  conversationsTotal: number;
  archivedConversationsTotal: number;
  errors: number;
  errorDetails: string[];
}

export interface GitScanConfiguration {
  roots: string[];
  maxDepth: number;
  excludedNames: string[];
}

export interface CodexQuotaWindow {
  usedPercent: number;
  remainingPercent: number;
  windowMinutes: number;
  resetsAt: number;
}

export interface CodexQuotaSnapshot {
  available: boolean;
  capturedAt?: string;
  planType?: string;
  resetCreditsAvailable?: number | null;
  resetCreditsStatus?: "available" | "unavailable" | "error";
  primary?: CodexQuotaWindow;
  secondary?: CodexQuotaWindow;
  sourceFile?: string;
  sourceModifiedAt?: string;
  freshness: "fresh" | "recent" | "stale" | "";
  selectionReason: string;
}

export interface CodexCliStatus {
  installed: boolean;
  authenticated: boolean;
  version: string;
  executablePath: string;
  message: string;
}

export interface WorkbenchNotification {
  id: string;
  kind: "codex_complete" | "codex_task" | "tapd_item" | "jenkins_publish";
  title: string;
  body: string;
  output: string;
  sourceId?: string;
  route: string;
  isRead: boolean;
  createdAt: string;
  readAt?: string;
  reviewStatus: "pending" | "accepted" | "follow_up";
  reviewNote: string;
  reviewedAt?: string;
}

export type InboxWorkflowStatus = "needs_decision" | "in_progress" | "done" | "archived";

export interface InboxItem {
  linkedTaskId?: string | null;
  linkedTaskStatus?: string | null;
  id: string;
  sourceType: "codex" | "tapd" | "tapd_job" | "task_suggestion" | "quick_capture" | "test" | "repository" | "video";
  sourceId: string;
  project: string;
  title: string;
  summary: string;
  detail: string;
  route: string;
  priority: "high" | "normal" | "low";
  workflowStatus: InboxWorkflowStatus;
  sourceStatus: string;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectProfile {
  id: string;
  displayName: string;
  repositoryPath: string;
  tapdWorkspaceId: string;
  aliases: string[];
  category: string;
  createdAt: string;
  updatedAt: string;
}

export interface ProjectProfileUpdate {
  id: string;
  displayName: string;
  repositoryPath: string;
  tapdWorkspaceId: string;
  aliases: string[];
  category: string;
}

export interface ProjectMappingCounts {
  conversations: number;
  testRuns: number;
  workSessions: number;
}

export interface ProjectMappingPreview {
  before: ProjectMappingCounts;
  after: ProjectMappingCounts;
  added: ProjectMappingCounts;
  removed: ProjectMappingCounts;
  unmatched: ProjectMappingCounts;
  conflicts: string[];
  blockingConflicts: string[];
}

export interface ApifoxCredentialStatus {
  configured: boolean;
  source: string;
}

export type ApiSyncStatus = "never" | "syncing" | "ready" | "partial" | "stale" | "error";

export interface ApiSyncSelection {
  ids?: string[];
  tag?: string;
  module?: string;
  confirmRemoved?: string[];
}

export interface ApiSyncIssue {
  id: string;
  label: string;
  reason: string;
  module?: string;
  method?: string;
  fieldNames?: string;
}
export interface ApiSyncCheck {
  lastCompleteAt?: string | null;
  expected?: number | null;
  received: number;
  duplicates: number;
  added?: number;
  updated?: number;
  removed?: number;
  failed: ApiSyncIssue[];
  missing: ApiSyncIssue[];
  scope: string;
  note: string;
  checkedAt: string;
}

export interface ApiChange {
  id: number;
  endpointId: string;
  title: string;
  method: string;
  path: string;
  kind: "added" | "updated" | "removed";
  changes: string[];
  at: string;
}

export interface ApiSource {
  id: string;
  projectProfileId?: string | null;
  externalProjectId: string;
  apifoxProjectName: string;
  documentTitle: string;
  openapiVersion: string;
  syncStatus: ApiSyncStatus;
  endpointCount: number;
  lastSyncedAt?: string;
  lastError: string;
  createdAt: string;
  updatedAt: string;
}

export interface ApiSourceUpdate {
  id: string;
  externalProjectId: string;
  apifoxProjectName: string;
}

export interface ApiEndpointFilter {
  query: string;
  method: string;
  tag: string;
  deprecated?: boolean;
}

export interface ApiEndpointSummary {
  remoteId?: string;
  moduleId?: string;
  fieldMatch?: string;
  changed?: boolean;
  favorite?: boolean;
  id: string;
  sourceId: string;
  operationId: string;
  method: string;
  path: string;
  title: string;
  description: string;
  tags: string[];
  deprecated: boolean;
  updatedAt: string;
  documentHash: string;
}

export interface ApiEndpointDetail extends ApiEndpointSummary {
  externalProjectId: string;
  apifoxProjectName: string;
  documentTitle: string;
  openapiVersion: string;
  lastSyncedAt?: string;
  document: Record<string, unknown>;
}

export interface ApiSyncSummary {
  sourceId: string;
  projectName: string;
  status: ApiSyncStatus;
  added: number;
  updated: number;
  removed: number;
  total: number;
  syncedAt?: string;
  error: string;
}

export interface ApiTestConfig {
  sourceId: string;
  baseUrl: string;
  tokenHeader: string;
  tokenConfigured: boolean;
}

export interface ApiTestConfigUpdate {
  sourceId: string;
  baseUrl: string;
  tokenHeader: string;
  token: string;
}

export interface ApiTestResult {
  url: string;
  method: string;
  status: number;
  statusText: string;
  success: boolean;
  elapsedMs: number;
  contentType: string;
  requestData: unknown;
  responseData: unknown;
  truncated: boolean;
}

export interface ApiTestPreview {
  endpointId: string;
  url: string;
  urlTemplate: string;
  method: string;
  contentType: string;
  headers: Record<string,string>;
  requestData: unknown;
  body: unknown | null;
  requiresConfirmation: boolean;
  warning: string;
}

export interface ApiTestExecutionRequest {
  endpointId: string;
  url: string;
  body: unknown | null;
  confirmed: boolean;
  parameters?: { name: string; location: string; value: unknown }[];
}

export interface ApiTagExport {
  parts?: number;
  sourceId: string;
  tagPath: string;
  openapiUrl: string;
  endpointCount: number;
  available: boolean;
}

export interface ApiCodeTemplate {
  sourceId: string;
  client: "request" | "axios" | "uni-request";
  functionPrefix: string;
  importPath: string;
  includeImport: boolean;
  typescript: boolean;
}

export interface NotificationSyncSummary {
  filesScanned: number;
  notificationsCreated: number;
}

export interface EmailNotificationStatus {
  configured: boolean;
  enabled: boolean;
  state: "unconfigured" | "unverified" | "disabled" | "ready" | "error";
  maskedEmail: string;
  lastError: string;
  retryingCount: number;
  failedCount: number;
}

export interface VipStatus {
  active: boolean;
}

export interface GitScanSummary {
  repositoriesFound: number;
  commitsImported: number;
  snapshotsCreated: number;
  errors: number;
  errorDetails: string[];
}

export interface GitScanStatus {
  lastScannedAt: string;
  errors: string[];
}

export interface RepositoryAsset {
  path: string;
  name: string;
  isPinned: boolean;
  isHidden: boolean;
  category: string;
  purpose: string;
  technologyStack: string;
  mainModules: string;
  installCommand: string;
  startCommand: string;
  testCommand: string;
  buildCommand: string;
  commandSource: string;
  remoteUrl: string;
  defaultBranch: string;
  hasUncommittedChanges: boolean;
  changedFileCount: number;
  aheadCount: number;
  behindCount: number;
  inferenceStatus: string;
  manuallyConfirmed: boolean;
  lastScannedAt: string;
  updatedAt: string;
  healthLevel: string;
  healthSummary: string;
  commitCount: number;
  lastCommitSubject: string;
  lastCommitAt: string;
  conversationCount: number;
  lastActivityAt: string;
  runtimeStatus: "" | "starting" | "running" | "failed" | "stopped";
  runtimeLocalUrl: string;
  runtimeError: string;
  runtimeStartedAt: string;
  runtimeLogPath: string;
  runtimeLogExcerpt: string;
  pendingLevel: "none" | "low" | "medium" | "high";
  pendingSummary: string;
  nextAction: string;
}

export interface RepositoryAssetUpdate {
  path: string;
  category: string;
  purpose: string;
  technologyStack: string;
  mainModules: string;
  installCommand: string;
  startCommand: string;
  testCommand: string;
  buildCommand: string;
  commandSource: string;
}

export interface ProjectLaunchResult {
  projectPath: string;
  projectName: string;
  command: string;
  processId: number;
  managed: boolean;
  message: string;
  status: string;
  startedAt: string;
  localUrl: string;
  logPath: string;
}

export interface RunningProjectProcess {
  projectPath: string;
  projectName: string;
  command: string;
  processId: number;
  status: "starting" | "running" | "failed" | "stopped";
  startedAt: string;
  localUrl: string;
  logPath: string;
  logExcerpt: string;
  errorMessage: string;
}

export interface RepositoryAssociation {
  id: string;
  kind: "codex" | "test" | "work" | "tapd" | "report" | "deployment" | "docs" | "build" | "remote" | "runtime";
  title: string;
  subtitle: string;
  status: string;
  updatedAt: string;
  route: string;
}

export interface ProjectOverview {
  name: string;
  ambiguous: boolean;
  minutes: number | null;
  tokens: number;
  tapd: Array<{ id: string; name: string; pending: number | null; syncFailed: boolean }>;
  api: { sourceId: string; status: string; added: number; updated: number; removed: number } | null;
  failedTests: Array<{ id: string; title: string }>;
  tasks: Array<{ id: string; title: string }>;
}

export interface RepositoryAssetDetails {
  conversations: Array<{ id: string; title: string; updatedAt: string; archived: boolean }>;
  commits: Array<{ hash: string; subject: string; committedAt: string; authorName: string; authorEmail: string }>;
  commitPlan?: CommitPlan;
  associations: RepositoryAssociation[];
  nextAction: string;
}

export interface JenkinsConnectionStatus {
  configured: boolean;
  baseUrl: string;
  username: string;
  version: string;
  lastVerifiedAt: string;
}

export interface JenkinsJob {
  name: string;
  displayName: string;
  fullName: string;
  url: string;
  className: string;
  favorite: boolean;
  viewNames: string[];
}

export interface JenkinsBranchOptions {
  jobFullName: string;
  parameterName: string;
  branches: string[];
}

export interface JenkinsPipelineStage {
  id: string;
  name: string;
  status: string;
  durationMs: number;
}

export interface JenkinsChange {
  commitId: string;
  message: string;
  author: string;
  timestamp?: number;
}

export interface JenkinsPublishRecord {
  canonicalProject?: string | null;
  id: string;
  jobName: string;
  jobFullName: string;
  jobUrl: string;
  branchParameter: string;
  branch: string;
  queueId?: number;
  queueUrl: string;
  buildNumber?: number;
  buildUrl: string;
  status: "queued" | "running" | "success" | "failed" | "aborted";
  syncState: "synced" | "reconnecting";
  queueReason: string;
  currentStage: string;
  stages: JenkinsPipelineStage[];
  changes: JenkinsChange[];
  imageVersion: string;
  startedAt: string;
  buildStartedAt?: string;
  finishedAt?: string;
  updatedAt: string;
  result: string;
  errorMessage: string;
}

export interface TapdStatus {
  configured: boolean;
  source: string;
  authMode: "token" | "basic";
  workspaceId: string;
  workspaceName: string;
  owner: string;
  lastSyncedAt?: string;
  itemCount: number;
  warnings: string[];
  autoFixEnabled: boolean;
  autoFixRepositoryPath: string;
  automationPaused: boolean;
  projects: TapdProjectConfig[];
}

export interface TapdProjectConfig {
  workspaceId: string;
  workspaceName: string;
  owner: string;
  enabled: boolean;
  sortOrder: number;
  repositoryPath: string;
  autoEnabled: boolean;
  autoExecute: boolean;
  triggerStatuses: string[];
  completionStatus: string;
  lastSyncedAt?: string;
  lastError: string;
  itemCount: number;
}

export interface TapdProjectInput {
  workspaceId: string;
  workspaceName: string;
  owner: string;
  enabled: boolean;
  sortOrder: number;
}

export interface TapdProjectAutomationInput {
  workspaceId: string;
  repositoryPath: string;
  autoEnabled: boolean;
  autoExecute: boolean;
  triggerStatuses: string[];
  completionStatus: string;
}

export interface GitCredentialStatus {
  configured: boolean;
  username: string;
  source: string;
}

export interface GitChangedFile {
  path: string;
  indexStatus: string;
  worktreeStatus: string;
  label: string;
}

export interface GitRepositoryStatus {
  repositoryPath: string;
  stagedRevision?: string;
  currentBranch: string;
  branches: string[];
  remoteBranches: string[];
  remoteUrl: string;
  upstream: string;
  ahead: number;
  behind: number;
  userName: string;
  userEmail: string;
  hasUncommittedChanges: boolean;
  mergeInProgress: boolean;
  hasWorkbenchStash: boolean;
  changedFiles: GitChangedFile[];
  credential: GitCredentialStatus;
}

export interface GitFileDiff {
  path: string;
  stagedDiff: string;
  unstagedDiff: string;
  truncated: boolean;
  additions: number;
  modifications: number;
  deletions: number;
}

export interface GitCommitFile {
  path: string;
  status: string;
  label: string;
}

export interface GitCommitFileDiff {
  path: string;
  diff: string;
  truncated: boolean;
  additions: number;
  modifications: number;
  deletions: number;
}

export interface GitOperationResult {
  message: string;
  output: string;
  commitHash: string;
}

export interface GitPullConflict {
  files: string[];
  aiBlockedFiles: string[];
  localHead: string;
  remoteHead: string;
}

export interface GitPullResult extends GitOperationResult {
  conflict: GitPullConflict | null;
}

export interface GitSmartSyncResult {
  message: string;
  output: string;
  conflictsResolved: boolean;
  conflict: GitSmartConflict | null;
  reviewDiff: string;
  reviewTruncated: boolean;
  expectedState: string;
  stagedFiles: string[];
}

export interface GitSmartConflict {
  phase: "sync" | "restore";
  files: string[];
  aiBlockedFiles: string[];
  reason: string;
}

export interface GitSmartProgress {
  phase: "sync" | "restore" | "merge" | "commit";
  detail: string;
}

export interface TapdWorkItem {
  itemKey: string;
  id: string;
  workspaceId: string;
  itemType: "bug" | "task" | "story";
  title: string;
  description: string;
  status: string;
  statusLabel: string;
  priority: string;
  owner: string;
  creator: string;
  iterationId: string;
  beginDate: string;
  dueDate: string;
  createdAt: string;
  modifiedAt: string;
  sourceUrl: string;
  syncedAt: string;
}

export interface TapdSyncSummary {
  projectsSynced: number;
  bugs: number;
  tasks: number;
  stories: number;
  total: number;
  notificationsCreated: number;
  warnings: string[];
  syncedAt: string;
  autoJobsStarted: number;
  autoJobsQueued: number;
  autoJobsSkipped: number;
}

export interface TapdCodexJob {
  id: string;
  itemKey: string;
  itemId: string;
  workspaceId: string;
  repositoryPath: string;
  status: "queued" | "running" | "completed" | "failed";
  threadId?: string;
  output: string;
  errorMessage: string;
  baselineHead: string;
  baselineWorktree: string;
  resultHead: string;
  changedFiles: string[];
  testSummary: string;
  reviewStatus: "pending" | "accepted" | "changes_requested";
  reviewSteps?: Array<{ key: string; label: string; state: "pending" | "failed" | "done" | "skipped" | "unknown"; detail: string }>;
  reviewNote: string;
  reviewedAt?: string;
  triggerSource: "manual" | "auto";
  sourceModifiedAt: string;
  triggerReason: string;
  executionMode: "automatic" | "manual";
  executionBlockReason: string;
  startedAt?: string;
  completedAt?: string;
  testRequired: boolean;
  processReportPath: string;
  createdAt: string;
  updatedAt: string;
}

export interface TapdAutoFixSettings {
  enabled: boolean;
  repositoryPath: string;
}

export interface CommitPlanGroup {
  id: string; title: string; commitMessage: string; files: string[]; riskNotes: string; verificationNotes: string; status: string;
}

export type CommitGroupingMode = "single" | "feature";

export interface CommitPlan {
  expectedState?: string | null;
  id: string;
  repositoryPath: string;
  status: string;
  riskLevel: string;
  summary: string;
  groupingMode: CommitGroupingMode;
  generator: "deepseek" | "rules";
  model: string;
  generationWarning: string;
  excludedFiles: string[];
  createdAt: string;
  groups: CommitPlanGroup[];
}

export interface TokenSummary {
  archivedCount?: number;
  resetCount?: number;
  undatedTokens?: number;
  missingUsage?: number;
  mismatchCount?: number;
  unverifiedTokens?: number;
  conversationCount: number;
  messageCount: number;
  activeDays: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
}

export interface ConversationMetric {
  id: string;
  title?: string;
  cwd?: string;
  project: string;
  model?: string;
  updatedAt?: string;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
  contextUsedTokens: number;
  contextWindow: number;
  archived: boolean;
}

export interface TokenTrendPoint {
  date: string;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
}

export interface ProjectTokenMetric {
  project: string;
  conversationCount: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
}

export interface ModelTokenMetric {
  model: string;
  conversationCount: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
}

export interface HistoricalReportSummary {
  activeDays: number;
  activeWeeks: number;
  dailyGenerated: number;
  weeklyGenerated: number;
  existingSkipped: number;
  dailyUpdated: number;
  weeklyUpdated: number;
  lockedSkipped: number;
  filesScanned: number;
  normalFilesScanned: number;
  archivedFilesScanned: number;
  conversationsTotal: number;
  archivedConversationsTotal: number;
  messagesTotal: number;
  firstDate?: string;
  lastDate?: string;
}

export interface HistoryCoverage {
  conversations: number;
  archivedConversations: number;
  messages: number;
  activeDays: number;
  activeWeeks: number;
  dailyReports: number;
  weeklyReports: number;
  firstDate?: string;
  lastDate?: string;
}

export interface SuggestionSyncSummary {
  conversationSuggestions: number;
  reportSuggestions: number;
  testSuggestions: number;
}

export interface DailyActivity {
  publishCount: number;
  publishesSucceeded: number;
  date: string;
  conversationCount: number;
  archivedConversationCount: number;
  messageCount: number;
  userMessages: number;
  assistantMessages: number;
  inputTokens: number;
  cachedInputTokens: number;
  outputTokens: number;
  reasoningOutputTokens: number;
  totalTokens: number;
  gitCommits: number;
  contentIdeaCount: number;
  dailyReportId?: string;
  weeklyReportId?: string;
  workMinutes: number;
  estimatedWorkMinutes: number;
  manualWorkMinutes: number;
  testRuns: number;
  testsPassed: number;
  knowledgeCount: number;
  taskActivityCount: number;
  quickCaptureCount: number;
  completedVideoCount: number;
}

export interface WorkspaceSearchResult {
  id: string;
  kind: "项目" | "缺陷" | "任务" | "Codex 对话" | "报告" | "知识" | "内容" | "接口";
  title: string;
  subtitle: string;
  date?: string;
  route: string;
}

export interface ContentIdea {
  id: string;
  ideaDate: string;
  contentType: "tech" | "reasoning";
  category: string;
  title: string;
  hook: string;
  script: string;
  storyboard: string;
  visualPrompts: string;
  editingGuide: string;
  coverTitle: string;
  status: "candidate" | "selected" | "rejected" | "published";
  source: "local" | "deepseek";
  createdAt: string;
  updatedAt: string;
}

export interface ReportRecord {
  bodyLoaded?: boolean;
  sectionProjects?: string[];
  project?: string;
  manual?: boolean;
  hasDraft?: boolean;
  hasCandidate?: boolean;
  id: string;
  reportType: "daily" | "weekly" | "monthly";
  periodStart: string;
  periodEnd: string;
  title: string;
  contentMarkdown: string;
  aiSummary: string;
  status: "draft" | "locked";
  createdAt: string;
  updatedAt: string;
}

export interface ReportSource {
  kind: "Codex 对话" | "Git 提交" | "任务" | "测试" | "TAPD 缺陷" | "Jenkins 发布";
  id: string;
  title: string;
  project: string;
  date: string;
  detail: string;
}

export interface KnowledgeItem {
  id: string;
  kind: "decision" | "experience" | "risk" | "skill";
  title: string;
  content: string;
  project?: string;
  sourceType?: "manual" | "conversation" | "report" | "api";
  sourceId?: string;
  tags: string;
  confirmed: boolean;
  createdAt: string;
  updatedAt: string;
  automatic?: boolean;
  staleReason?: string;
  mappedProject?: string;
}

export interface KnowledgeSyncSummary {
  conversationsScanned: number;
  itemsGenerated: number;
  decisions: number;
  experiences: number;
  risks: number;
  skills: number;
}

export interface AiFeatureModels {
  commit: string;
  report: string;
  knowledge: string;
}

export interface AiStatus {
  configured: boolean;
  source: string;
  model: string;
  models?: AiFeatureModels;
}

export type TranslationDirection = "zh-to-en" | "en-to-zh";

export interface TranslationCandidate {
  label: string;
  text: string;
}

export interface ErrorTranslation {
  meaning: string;
  possibleCauses: string[];
  solutions: string[];
}

export interface KnowledgeAnswer {
  answer: string;
  localReason?: string;
  sources: Array<{ id: string; title: string; sourceType: string; sourceId?: string }>;
}

export interface TestCapabilities {
  mock: boolean;
  realApi: boolean;
  sourceStyle: boolean;
  browserStyle: boolean;
}

export type TestMode = "mock" | "real" | "source-style" | "browser-style";
export type TestRunStatus = "queued" | "running" | "passed" | "failed" | "blocked" | "error" | "cancelled";

export interface TestProject {
  inspected?: boolean;
  path: string;
  name: string;
  projectKind: "vue" | "uni-app" | "web" | "unknown";
  caseCount: number;
  pageCount: number;
  capabilities: TestCapabilities;
  warnings: string[];
  menuSources?: string[];
  dynamicMenuCount?: number;
}

export interface TestScenario {
  id: string;
  title: string;
  description: string;
  mode: TestMode;
  defaultSelected: boolean;
}

export interface TestSuite {
  id: "common-real" | "dedicated-real";
  name: string;
  description: string;
  kind: "common" | "dedicated";
  readOnly: boolean;
  specPath?: string;
}

export interface TestCaseGenerationJob {
  id: string;
  projectPath: string;
  menuId: string;
  menuName: string;
  status: "queued" | "running" | "completed" | "failed";
  progressPercent: number;
  progressMessage: string;
  errorMessage: string;
  generatedSpecPath?: string;
  createdAt: string;
  finishedAt?: string;
}

export interface TestArtifact {
  name: string;
  path: string;
  contentType: string;
  kind: "screenshot" | "trace" | "log" | "attachment";
}

export interface TestScenarioResult {
  id: string;
  title: string;
  status: "passed" | "failed" | "skipped" | "blocked";
  durationMs: number;
  purpose: string;
  steps: string[];
  checks: string[];
  errorMessage: string;
  artifacts: TestArtifact[];
}

export interface TestPreflight {
  ready: boolean;
  status: "ready" | "blocked";
  checks: Array<{ name: string; passed: boolean; detail: string }>;
  warnings: string[];
}

export interface TestMenu {
  id: string;
  project: string;
  projectPath: string;
  projectKind: TestProject["projectKind"];
  name: string;
  route: string;
  sourcePath: string;
  caseId?: string;
  hasCaseFile: boolean;
  caseFilePath?: string;
  canCreateCaseFile: boolean;
  capabilities: TestCapabilities;
  tested: boolean;
  latestStatus?: TestRunStatus;
  latestTime?: string;
  latestReportPath?: string;
}

export interface TestRun {
  id: string;
  menuId: string;
  project: string;
  projectPath: string;
  menuName: string;
  mode: TestMode;
  status: TestRunStatus;
  startedAt: string;
  finishedAt?: string;
  reportMarkdown: string;
  sourceReportPath?: string;
  outputExcerpt: string;
  errorMessage: string;
  selectedScenarios: string[];
  scenarioResults: TestScenarioResult[];
  artifacts: TestArtifact[];
  totalCount: number;
  passedCount: number;
  failedCount: number;
  skippedCount: number;
  durationMs: number;
  exitCode?: number;
  environmentSummary: string;
  cleanupStatus: "not-applicable" | "completed" | "failed" | "unknown";
}

export interface StartTestOptions {
  projectPath: string;
  menuId: string;
  mode: TestMode;
  selectedScenarios: string[];
  testSuiteId?: TestSuite["id"];
  createCaseFile?: boolean;
  confirmedRealWrite?: boolean;
  account?: string;
  token?: string;
  useEnvironmentToken?: boolean;
}

export interface ApiContract {
  id: string;
  featureId: string;
  platform: "PC" | "APP";
  method: string;
  url: string;
  sourceFile: string;
  verificationLevel: "static" | "api" | "browser";
}

export interface RegressionEvidence {
  platform: "PC" | "APP";
  verificationType: "static" | "api" | "browser";
  status: "passed" | "failed" | "unverified";
  resultSummary: string;
  sourcePath: string;
  verifiedAt?: string;
}

export interface FeatureParity {
  id: string;
  domain: string;
  featureName: string;
  pcPage: string;
  appPage: string;
  parityStatus: "pending" | "static-aligned" | "confirmed" | "different" | "pc-only" | "app-only";
  evidence: string[];
  intentionalDifference: boolean;
  manuallyConfirmed: boolean;
  updatedAt: string;
  contracts: ApiContract[];
  regression: RegressionEvidence[];
}

export interface ParitySyncSummary {
  featureCount: number;
  pcFeatureCount: number;
  appFeatureCount: number;
  matchedCount: number;
  pcOnlyCount: number;
  appOnlyCount: number;
  contractCount: number;
  regressionCount: number;
  alignedCount: number;
  pendingCount: number;
  sourceMessage: string;
}

export interface ToolchainInstallation {
  id: string;
  toolName: string;
  version: string;
  executablePath: string;
  source: string;
  pathPriority: number;
  scannedAt: string;
}

export interface ToolchainConflict {
  id: string;
  toolName: string;
  conflictType: "multiple-paths" | "version-mismatch";
  summary: string;
  recommendedAction: string;
  status: "unconfirmed" | "confirmed" | "ignored";
  detectedAt: string;
}

export interface ToolchainInventory {
  installations: ToolchainInstallation[];
  conflicts: ToolchainConflict[];
}

export interface AuditCheck {
  checkType: string;
  target: string;
  status: "passed" | "attention" | "failed";
  summary: string;
  detailsJson: string;
  checkedAt?: string;
}

export interface WeeklyAudit {
  id: string;
  weekStart: string;
  status: "passed" | "attention" | "failed" | "running";
  scheduledAt: string;
  startedAt?: string;
  finishedAt?: string;
  summary: string;
  catchUpRun: boolean;
  checks: AuditCheck[];
}

export interface VideoItem {
  id: string;
  title: string;
  project: string;
  path: string;
  folder: string;
  sourceRoot: string;
  fileName: string;
  extension: string;
  sizeBytes: number;
  modifiedAt: string;
  status: "final" | "output" | "render";
  coverPath?: string;
  collection: "human-weakness" | "tech" | "reasoning";
}

export interface VideoJobDeliverable {
  kind: "script" | "video" | "cover" | "publish";
  path: string;
  status: "ready" | "missing";
  qualitySummary: string;
  checkedAt?: string;
}

export interface VideoJob {
  id: string;
  title: string;
  videoType: "human-weakness" | "tech" | "reasoning";
  status: "queued" | "running" | "finalizing" | "complete" | "needs-attention" | "failed";
  currentStage: "selection" | "codex" | "script" | "assets" | "voice" | "composition" | "quality" | "render" | "finalizing" | "failed" | "cover" | "publish" | "delivery";
  progressPercent: number;
  progressMessage: string;
  lastProgressAt?: string;
  projectRoot: string;
  failureReason: string;
  manuallyConfirmedType: boolean;
  contentIdeaId?: string;
  skillName: string;
  codexThreadId?: string;
  codexOutput: string;
  cliLogPath: string;
  startedAt?: string;
  completedAt?: string;
  createdAt: string;
  updatedAt: string;
  deliverables: VideoJobDeliverable[];
}

export interface VideoPipelineSummary {
  jobCount: number;
  completeCount: number;
  needsAttentionCount: number;
  techSamples: number;
  reasoningSamples: number;
  humanWeaknessSamples: number;
}

export interface VideoDeliverable {
  kind: "video" | "cover" | "script" | "publish";
  label: string;
  path?: string;
  fileName?: string;
  content?: string;
  available: boolean;
}

export interface VideoProjectDetails {
  projectRoot: string;
  deliverables: VideoDeliverable[];
}

export type WorkSessionSource = "estimated" | "manual";

export interface WorkSession {
  id: string;
  date: string;
  startTime: string;
  endTime: string;
  durationMinutes: number;
  project: string;
  workType: string;
  source: WorkSessionSource;
  note: string;
  createdAt: string;
  updatedAt: string;
}

export interface WorkBreakdown {
  name: string;
  minutes: number;
}

export interface DailyWorkMinutes {
  date: string;
  minutes: number;
  estimatedMinutes: number;
  manualMinutes: number;
}

export interface WorkSummary {
  effectiveMinutesById?: Record<string,number>;
  startDate: string;
  endDate: string;
  totalMinutes: number;
  estimatedMinutes: number;
  manualMinutes: number;
  hasManualCorrections: boolean;
  byProject: WorkBreakdown[];
  byType: WorkBreakdown[];
  daily: DailyWorkMinutes[];
}

export interface WorkTimeSettings {
  gapMinutes: number;
}

export function isTauriRuntime() {
  return "__TAURI_INTERNALS__" in window;
}

export async function listTasks(): Promise<WorkTask[]> {
  return invoke<WorkTask[]>("list_tasks");
}

export async function saveTask(task: WorkTask): Promise<void> {
  await invoke("save_task", { task });
}

export async function deleteTask(id: string): Promise<void> {
  await invoke("delete_task", { id });
}

export async function databaseHealth(): Promise<DatabaseHealth> {
  return invoke<DatabaseHealth>("database_health");
}

export async function getSystemPerformanceSnapshot(): Promise<SystemPerformanceSnapshot> {
  return invoke<SystemPerformanceSnapshot>("system_performance_snapshot");
}

export async function optimizeSystemMemory(): Promise<MemoryOptimizationResult> {
  return invoke<MemoryOptimizationResult>("optimize_system_memory");
}

export interface VideoPublishRecord {
  id: string;
  videoJobId: string;
  title: string;
  videoType: VideoJob["videoType"];
  platform: string;
  status: "ready" | "published";
  publishUrl: string;
  publishedAt?: string;
  views: number;
  likes: number;
  comments: number;
  favorites: number;
  notes: string;
  updatedAt: string;
}

export type SaveVideoPublishRecord = Omit<VideoPublishRecord, "id" | "title" | "videoType" | "updatedAt">;

export interface KnowledgeVersion {
  id: string;
  knowledgeId: string;
  versionNumber: number;
  title: string;
  content: string;
  tags: string;
  changeSource: "manual_edit" | "auto_sync";
  createdAt: string;
}

export interface KnowledgeCodexJob {
  id: string;
  knowledgeId: string;
  repositoryPath: string;
  instruction: string;
  status: "running" | "completed" | "failed";
  threadId?: string;
  output: string;
  errorMessage: string;
  createdAt: string;
  updatedAt: string;
}

export interface TestRecommendation {
  menuId: string;
  project: string;
  projectPath: string;
  menuName: string;
  changedFiles: string[];
  reason: string;
  recommendedMode: TestRun["mode"];
  evidence: Array<{ file:string; reason:string; origin:string }>;
  endpoints: Array<{ id:string; sourceId:string; title:string; method:string; path:string; file:string }>;
  scenarios: string[];
  executable: boolean;
}

export async function getBackupStatus(): Promise<BackupStatus> {
  return invoke<BackupStatus>("backup_status");
}

export async function getTrayIconStyle(): Promise<TrayIconStyle> {
  return invoke<TrayIconStyle>("tray_icon_style");
}

export async function setTrayIconStyle(style: TrayIconStyle): Promise<TrayIconStyle> {
  return invoke<TrayIconStyle>("set_tray_icon_style", { style });
}

export async function createDatabaseBackup(): Promise<BackupEntry> {
  return invoke<BackupEntry>("create_database_backup");
}

export async function exportDatabaseBackup(): Promise<BackupEntry> {
  return invoke<BackupEntry>("export_database_backup");
}

export async function restoreDatabaseBackup(path: string): Promise<BackupStatus> {
  return invoke<BackupStatus>("restore_database_backup", { path });
}

export async function checkForUpdates(): Promise<UpdateStatus> {
  // 版本检查是后台联网请求，不计入业务页面的全屏加载等待。
  return tauriInvoke<UpdateStatus>("check_for_updates");
}

export async function getUpdaterProxy(): Promise<string | null> {
  return invoke<string | null>("updater_proxy");
}

export async function listQuickCaptures(includeArchived = false): Promise<QuickCapture[]> {
  return invoke<QuickCapture[]>("list_quick_captures", { includeArchived });
}

export async function saveQuickCapture(input: Pick<QuickCapture,"kind"|"content"|"sourceUrl"> & { id?: string }): Promise<QuickCapture> {
  return invoke<QuickCapture>("save_quick_capture", { input });
}

export async function archiveQuickCapture(id: string): Promise<void> {
  await invoke("archive_quick_capture", { id });
}

export interface TapdAutomationPreviewItem {
  itemKey: string;
  itemId: string;
  title: string;
  statusLabel: string;
  priority: string;
  dueDate: string;
  triggerReason: string;
}

export interface TapdAutomationPreview {
  workspaceId: string;
  totalItems: number;
  matchedCount: number;
  pendingCount: number;
  items: TapdAutomationPreviewItem[];
}

export async function deleteQuickCapture(id: string): Promise<void> {
  await invoke("delete_quick_capture", { id });
}

export async function getDailyCheckin(date: string): Promise<DailyCheckin | null> {
  return invoke<DailyCheckin | null>("get_daily_checkin", { date });
}

export async function saveDailyCheckin(checkin: DailyCheckin): Promise<DailyCheckin> {
  return invoke<DailyCheckin>("save_daily_checkin", { checkin });
}

export async function scanCodexSessions(): Promise<CodexScanSummary> {
  return invoke<CodexScanSummary>("scan_codex_sessions");
}

export function recalculateTokenUsage() {
  return invoke<{ events: number; correctedConversations: number }>("recalculate_token_usage");
}

export async function getCodexQuota(): Promise<CodexQuotaSnapshot> {
  return invoke<CodexQuotaSnapshot>("codex_quota");
}

export async function getCodexCliStatus(): Promise<CodexCliStatus> {
  return invoke<CodexCliStatus>("codex_cli_status");
}

export async function syncCodexNotifications(): Promise<NotificationSyncSummary> {
  return invoke<NotificationSyncSummary>("sync_codex_notifications");
}

export async function listNotifications(limit = 30): Promise<WorkbenchNotification[]> {
  return invoke<WorkbenchNotification[]>("list_notifications", { limit });
}

export async function markNotificationRead(id: string): Promise<void> {
  await invoke("mark_notification_read", { id });
}

export async function markAllNotificationsRead(): Promise<void> {
  await invoke("mark_all_notifications_read");
}

export async function reviewNotification(id: string, decision: "accepted" | "follow_up", note = ""): Promise<void> {
  await invoke("review_notification", { id, decision, note });
}

export async function listInboxItems(status?: InboxWorkflowStatus, limit = 200): Promise<InboxItem[]> {
  return invoke<InboxItem[]>("list_inbox_items", { status: status || null, limit });
}

export async function updateInboxStatus(id: string, status: InboxWorkflowStatus): Promise<void> {
  await invoke("update_inbox_status", { id, status });
}

export async function createTaskFromInbox(id: string): Promise<string> {
  return invoke<string>("create_task_from_inbox", { id });
}

export async function listProjectProfiles(): Promise<ProjectProfile[]> {
  return invoke<ProjectProfile[]>("list_project_profiles");
}

export async function saveProjectProfile(profile: ProjectProfileUpdate): Promise<ProjectProfile> {
  return invoke<ProjectProfile>("save_project_profile", { profile });
}

export async function previewProjectProfile(profile: ProjectProfileUpdate): Promise<ProjectMappingPreview> {
  return invoke<ProjectMappingPreview>("preview_project_profile", { profile });
}

export async function getApifoxCredentialStatus(): Promise<ApifoxCredentialStatus> {
  return invoke<ApifoxCredentialStatus>("apifox_credential_status");
}

export async function saveApifoxToken(token: string): Promise<void> {
  await invoke("save_apifox_token", { token });
}

export async function clearApifoxToken(): Promise<void> {
  await invoke("clear_apifox_token");
}

export async function listApiSources(): Promise<ApiSource[]> {
  return invoke<ApiSource[]>("list_api_sources");
}

export async function saveApiSource(source: ApiSourceUpdate): Promise<ApiSource> {
  return invoke<ApiSource>("save_api_source", { source });
}

export async function removeApiSource(sourceId: string): Promise<void> {
  await invoke("remove_api_source", { sourceId });
}

export async function syncApiSource(sourceId: string, selection?: ApiSyncSelection): Promise<ApiSyncSummary> {
  return invoke<ApiSyncSummary>("sync_api_source", { sourceId, selection: selection ?? null });
}

export function apiSyncCheck(sourceId: string) {
  return invoke<ApiSyncCheck | null>("api_sync_check", { sourceId });
}

export function apiChangeLog(sourceId: string, endpointId?: string, before?: number) {
  return invoke<ApiChange[]>("api_change_log", { sourceId, endpointId, before });
}

export function apiProjectLink(repositoryPath: string, sourceId?: string) {
  return invoke<string | null>("api_project_link", { repositoryPath, sourceId });
}

export function setApiFavorite(endpointId: string, favorite: boolean) {
  return invoke<void>("set_api_favorite", { endpointId, favorite });
}

export async function syncAllApiSources(): Promise<ApiSyncSummary[]> {
  return invoke<ApiSyncSummary[]>("sync_all_api_sources");
}

export async function listApiEndpoints(sourceId: string, filter?: ApiEndpointFilter): Promise<ApiEndpointSummary[]> {
  return invoke<ApiEndpointSummary[]>("list_api_endpoints", { sourceId, filter: filter || null });
}

export async function getApiEndpoint(endpointId: string): Promise<ApiEndpointDetail> {
  return invoke<ApiEndpointDetail>("get_api_endpoint", { endpointId });
}

export async function getApiTagExport(sourceId: string, tagPath: string): Promise<ApiTagExport> {
  return invoke<ApiTagExport>("get_api_tag_export", { sourceId, tagPath });
}

export async function getApiTestConfig(sourceId: string): Promise<ApiTestConfig> {
  return invoke<ApiTestConfig>("get_api_test_config", { sourceId });
}

export async function saveApiTestConfig(config: ApiTestConfigUpdate): Promise<ApiTestConfig> {
  return invoke<ApiTestConfig>("save_api_test_config", { config });
}

export async function clearApiTestToken(sourceId: string): Promise<ApiTestConfig> {
  return invoke<ApiTestConfig>("clear_api_test_token", { sourceId });
}

export async function previewApiEndpointTest(endpointId: string): Promise<ApiTestPreview> {
  return invoke<ApiTestPreview>("preview_api_endpoint_test", { endpointId });
}

export async function executeApiEndpointTest(request: ApiTestExecutionRequest): Promise<ApiTestResult> {
  return invoke<ApiTestResult>("execute_api_endpoint_test", { request });
}

export async function getApiCodeTemplate(sourceId: string): Promise<ApiCodeTemplate> {
  return invoke<ApiCodeTemplate>("get_api_code_template", { sourceId });
}

export async function saveApiCodeTemplate(template: ApiCodeTemplate): Promise<ApiCodeTemplate> {
  return invoke<ApiCodeTemplate>("save_api_code_template", { template });
}

export async function renderApiEndpointMarkdown(endpointId: string): Promise<string> {
  return invoke<string>("render_api_endpoint_markdown", { endpointId });
}

export async function renderApiEndpointRequestCode(endpointId: string): Promise<string> {
  return invoke<string>("render_api_endpoint_request_code", { endpointId });
}

export async function getEmailNotificationStatus(): Promise<EmailNotificationStatus> {
  return invoke<EmailNotificationStatus>("email_notification_status");
}

export async function saveQqEmailConfig(email: string, authCode: string): Promise<void> {
  await invoke("save_qq_email_config", { email, authCode });
}

export async function deleteQqEmailConfig(): Promise<void> {
  await invoke("delete_qq_email_config");
}

export async function testQqEmail(): Promise<string> {
  return invoke<string>("test_qq_email");
}

export async function setCodexEmailEnabled(enabled: boolean): Promise<EmailNotificationStatus> {
  return invoke<EmailNotificationStatus>("set_codex_email_enabled", { enabled });
}

export async function retryFailedEmails(): Promise<EmailNotificationStatus> {
  return invoke<EmailNotificationStatus>("retry_failed_emails");
}

export async function getVipStatus(): Promise<VipStatus> {
  return invoke<VipStatus>("vip_status");
}

export async function activateVip(code: string): Promise<VipStatus> {
  return invoke<VipStatus>("activate_vip", { code });
}

export async function deactivateVip(): Promise<VipStatus> {
  return invoke<VipStatus>("deactivate_vip");
}

export async function scanGitRepositories(): Promise<GitScanSummary> {
  return invoke<GitScanSummary>("scan_git_repositories");
}

export async function getGitScanConfiguration(): Promise<GitScanConfiguration> {
  return invoke<GitScanConfiguration>("git_scan_configuration");
}

export async function getGitScanStatus(): Promise<GitScanStatus> {
  return invoke<GitScanStatus>("git_scan_status");
}

export async function saveGitScanConfiguration(configuration: GitScanConfiguration): Promise<void> {
  await invoke("save_git_scan_configuration", { configuration });
}

export async function listRepositoryAssets(): Promise<RepositoryAsset[]> {
  return invoke<RepositoryAsset[]>("list_repository_assets");
}

export interface WorkRecordContext {
  projects: string[];
  repositoryPath?: string | null;
  paths: string[];
  conversations: Array<{id:string; title:string; time:string}>;
  commits: Array<{id:string; title:string; time:string}>;
  recentTest?: Pick<TestRun,"id"|"menuName"|"status"|"startedAt"> | null;
  knowledge: Pick<KnowledgeItem,"id"|"title"|"updatedAt">[];
  taskIds: string[];
}
export function getWorkRecordContext(project:string) {
  return invoke<WorkRecordContext>("work_record_context",{project});
}

export function getProjectOverview(path: string) {
  return invoke<ProjectOverview>("project_overview", {path});
}

export async function getRepositoryAssetDetails(path: string): Promise<RepositoryAssetDetails> {
  return invoke<RepositoryAssetDetails>("repository_asset_details", { path });
}

export async function saveRepositoryAsset(asset: RepositoryAssetUpdate): Promise<void> {
  await invoke("save_repository_asset", { asset });
}

export async function generateCommitPlan(path: string, groupingMode: CommitGroupingMode, useAi = true, files?: string[], stagedRevision?: string): Promise<CommitPlan> {
  return invoke<CommitPlan>("generate_commit_plan", { path, groupingMode, useAi, files, stagedRevision });
}

export async function setRepositoryPinned(path: string, pinned: boolean): Promise<void> {
  await invoke("set_repository_pinned", { path, pinned });
}

export async function setRepositoryHidden(path: string, hidden: boolean): Promise<void> {
  await invoke("set_repository_hidden", { path, hidden });
}

export async function setRepositoryCategory(path: string, category: string): Promise<void> {
  await invoke("set_repository_category", { path, category });
}

export async function startRepositoryProject(path: string): Promise<ProjectLaunchResult> {
  return invoke<ProjectLaunchResult>("start_repository_project", { path });
}

export async function stopRepositoryProject(path: string): Promise<ProjectLaunchResult> {
  return invoke<ProjectLaunchResult>("stop_repository_project", { path });
}

export async function listRunningRepositoryProjects(): Promise<RunningProjectProcess[]> {
  return invoke<RunningProjectProcess[]>("list_running_repository_projects");
}

export async function openRepositoryRuntimeUrl(url: string): Promise<void> {
  await invoke("open_repository_runtime_url", { url });
}

export async function openRepositoryInEditor(path: string): Promise<void> {
  await invoke("open_repository_in_editor", { path });
}

export async function getJenkinsConnectionStatus(): Promise<JenkinsConnectionStatus> {
  return invoke<JenkinsConnectionStatus>("jenkins_connection_status");
}

export async function testJenkinsConnection(baseUrl: string, username: string, apiToken: string): Promise<JenkinsConnectionStatus> {
  return invoke<JenkinsConnectionStatus>("test_jenkins_connection", { baseUrl, username, apiToken });
}

export async function saveJenkinsConnection(baseUrl: string, username: string, apiToken: string): Promise<JenkinsConnectionStatus> {
  return invoke<JenkinsConnectionStatus>("save_jenkins_connection", { baseUrl, username, apiToken });
}

export async function listJenkinsJobs(): Promise<JenkinsJob[]> {
  return invoke<JenkinsJob[]>("list_jenkins_jobs");
}

export async function listJenkinsJobBranches(jobFullName: string): Promise<JenkinsBranchOptions> {
  return invoke<JenkinsBranchOptions>("list_jenkins_job_branches", { jobFullName });
}

export async function setJenkinsJobFavorite(jobFullName: string, favorite: boolean): Promise<void> {
  await invoke("set_jenkins_job_favorite", { jobFullName, favorite });
}

export async function setJenkinsJobDisplayName(jobFullName: string, displayName: string): Promise<void> {
  await invoke("set_jenkins_job_display_name", { jobFullName, displayName });
}

export async function triggerJenkinsPublish(jobFullName: string, branch: string): Promise<JenkinsPublishRecord> {
  return invoke<JenkinsPublishRecord>("trigger_jenkins_publish", { jobFullName, branch });
}

export async function listJenkinsPublishRecords(): Promise<JenkinsPublishRecord[]> {
  return invoke<JenkinsPublishRecord[]>("list_jenkins_publish_records");
}

export async function getJenkinsPublishStatus(id: string): Promise<JenkinsPublishRecord> {
  return invoke<JenkinsPublishRecord>("get_jenkins_publish_status", { id });
}

export async function openJenkinsUrl(url: string): Promise<void> {
  await invoke("open_jenkins_url", { url });
}

export async function getGitCredentialStatus(): Promise<GitCredentialStatus> {
  return invoke<GitCredentialStatus>("git_credential_status");
}

export async function saveGitDefaultCredential(username: string, password: string): Promise<void> {
  await invoke("save_git_default_credential", { username, password });
}

export async function clearGitDefaultCredential(): Promise<void> {
  await invoke("clear_git_default_credential");
}

export async function getGitRepositoryStatus(path: string): Promise<GitRepositoryStatus> {
  return invoke<GitRepositoryStatus>("git_repository_status", { path });
}

export async function fetchGitRepository(path: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_fetch_repository", { path });
}

export async function pullGitRepository(path: string): Promise<GitPullResult> {
  return invoke<GitPullResult>("git_pull_repository", { path });
}

export async function resolveGitPullConflicts(path: string, strategy: "local" | "remote" | "ai", localHead: string, remoteHead: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_resolve_pull_conflicts", { path, strategy, localHead, remoteHead });
}

export async function stageGitRepositoryChanges(path: string, files: string[]): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_stage_repository_changes", { path, files });
}

export async function getGitRepositoryFileDiff(path: string, file: string): Promise<GitFileDiff> {
  return invoke<GitFileDiff>("git_repository_file_diff", { path, file });
}

export async function getGitRepositoryCommitFiles(path: string, commitHash: string): Promise<GitCommitFile[]> {
  return invoke<GitCommitFile[]>("git_repository_commit_files", { path, commitHash });
}

export async function getGitRepositoryCommitFileDiff(path: string, commitHash: string, file: string): Promise<GitCommitFileDiff> {
  return invoke<GitCommitFileDiff>("git_repository_commit_file_diff", { path, commitHash, file });
}

export async function discardGitRepositoryChanges(path: string, files: string[]): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_discard_repository_changes", { path, files });
}

export async function smartSyncGitRepository(path: string, files: string[], strategy: "ai" | "local" | "remote" = "ai", progress?: (value: GitSmartProgress) => void, expectedState?: string): Promise<GitSmartSyncResult> {
  const onProgress = new Channel<GitSmartProgress>();
  onProgress.onmessage = (value) => progress?.(value);
  return invoke<GitSmartSyncResult>("git_smart_sync_repository", { path, files, strategy, onProgress, expectedState });
}

export async function unstageGitRepositoryChanges(path: string, files: string[]): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_unstage_repository_changes", { path, files });
}

export async function abortGitRepositoryMerge(path: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_abort_repository_merge", { path });
}

export async function stashGitRepositoryChanges(path: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_stash_repository_changes", { path });
}

export async function restoreGitRepositoryStash(path: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_restore_repository_stash", { path });
}

export async function pushGitRepository(path: string, expectedState?: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_push_repository", { path, expectedState });
}

export async function switchGitRepositoryBranch(path: string, branch: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_switch_repository_branch", { path, branch });
}

export async function mergeGitRepositoryBranch(path: string, branch: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_merge_repository_branch", { path, branch });
}

export async function revertGitRepositoryCommit(path: string, commitHash: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("git_revert_repository_commit", { path, commitHash });
}

export async function commitGitPlanGroup(path: string, groupId: string, commitMessage: string, expectedState?: string | null, stagedRevision?: string): Promise<GitOperationResult> {
  return invoke<GitOperationResult>("execute_commit_plan_group", { path, groupId, commitMessage, expectedState, stagedRevision });
}

export async function getTapdStatus(): Promise<TapdStatus> {
  return invoke<TapdStatus>("tapd_status");
}

export async function listTapdProjects(): Promise<TapdProjectConfig[]> {
  return invoke<TapdProjectConfig[]>("list_tapd_projects");
}

export async function saveTapdProject(project: TapdProjectInput): Promise<TapdProjectConfig> {
  return invoke<TapdProjectConfig>("save_tapd_project", { project });
}

export async function removeTapdProject(workspaceId: string): Promise<void> {
  await invoke("remove_tapd_project", { workspaceId });
}

export async function saveTapdProjectAutomation(settings: TapdProjectAutomationInput): Promise<TapdProjectConfig> {
  return invoke<TapdProjectConfig>("save_tapd_project_automation", { settings });
}

export async function previewTapdProjectAutomation(settings: TapdProjectAutomationInput): Promise<TapdAutomationPreview> {
  return invoke<TapdAutomationPreview>("preview_tapd_project_automation", { settings });
}

export async function setTapdAutomationPaused(paused: boolean): Promise<boolean> {
  return invoke<boolean>("set_tapd_automation_paused", { paused });
}

export async function saveTapdAutoFixSettings(enabled: boolean, repositoryPath: string): Promise<TapdAutoFixSettings> {
  return invoke<TapdAutoFixSettings>("save_tapd_auto_fix_settings", { enabled, repositoryPath });
}

export async function saveTapdCredentials(authMode: "token" | "basic", apiUser: string, apiPassword: string, accessToken: string, owner: string): Promise<void> {
  await invoke("save_tapd_credentials", { authMode, apiUser, apiPassword, accessToken, owner });
}

export async function clearTapdCredentials(): Promise<void> {
  await invoke("clear_tapd_credentials");
}

export async function testTapdConnection(): Promise<string> {
  return invoke<string>("test_tapd_connection");
}

export async function syncTapdItems(): Promise<TapdSyncSummary> {
  return invoke<TapdSyncSummary>("sync_tapd_items");
}

export async function listTapdItems(workspaceId?: string): Promise<TapdWorkItem[]> {
  return invoke<TapdWorkItem[]>("list_tapd_items", { workspaceId: workspaceId || null });
}

export async function listTapdCodexJobs(): Promise<TapdCodexJob[]> {
  return invoke<TapdCodexJob[]>("list_tapd_codex_jobs");
}

export async function executeTapdCodexJob(id: string): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("execute_tapd_codex_job", { id });
}

export async function readTapdProcessReport(id: string): Promise<string> {
  return invoke<string>("read_tapd_process_report", { id });
}

export async function startTapdCodexJob(itemKey: string, repositoryPath: string, additionalNote = ""): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("start_tapd_codex_job", { itemKey, repositoryPath, additionalNote });
}

export async function continueTapdCodexJob(id: string, note: string): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("continue_tapd_codex_job", { id, note });
}

export async function runTapdCodexJobTests(id: string): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("run_tapd_codex_job_tests", { id });
}

export async function retryTapdReviewSteps(id: string): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("retry_tapd_review_steps", { id });
}

export async function reviewTapdCodexJob(
  id: string, decision: "accepted" | "changes_requested", note = "", allowUntested = false, verifyOnly = false, expectedStatus?: string,
): Promise<TapdCodexJob> {
  return invoke<TapdCodexJob>("review_tapd_codex_job", { review: { id, decision, note, allowUntested, verifyOnly, expectedStatus } });
}

export function getTokenAnalysis(project?:string, syncProfiles=false) {
  return invoke<{
    summary:TokenSummary;
    conversations:ConversationMetric[];
    trend:TokenTrendPoint[];
    projects:ProjectTokenMetric[];
    models:ModelTokenMetric[];
  }>("token_analysis",{project,syncProfiles});
}

export async function getTokenSummary(project?:string): Promise<TokenSummary> {
  return invoke<TokenSummary>("token_summary",{ project });
}

export async function listConversationMetrics(limit = 50, conversationId?: string, project?:string): Promise<ConversationMetric[]> {
  return invoke<ConversationMetric[]>("list_conversation_metrics", { limit, conversationId, project });
}

export async function setConversationProject(id: string, project?: string): Promise<void> {
  await invoke("set_conversation_project", { id, project });
}

export async function getTokenTrend(days = 14, project?:string): Promise<TokenTrendPoint[]> {
  return invoke<TokenTrendPoint[]>("token_trend", { days, project });
}

export async function getProjectTokenMetrics(): Promise<ProjectTokenMetric[]> {
  return invoke<ProjectTokenMetric[]>("project_token_metrics");
}

export async function getModelTokenMetrics(project?:string): Promise<ModelTokenMetric[]> {
  return invoke<ModelTokenMetric[]>("model_token_metrics",{ project });
}

export async function searchWorkspace(query: string, kind="", offset=0): Promise<WorkspaceSearchResult[]> {
  return invoke<WorkspaceSearchResult[]>("search_workspace", { query, kind, offset });
}

export async function syncTaskSuggestions(): Promise<SuggestionSyncSummary> {
  return invoke<SuggestionSyncSummary>("sync_task_suggestions");
}

export async function listContentIdeas(date?: string, contentType: ContentIdea["contentType"] = "tech"): Promise<ContentIdea[]> {
  return invoke<ContentIdea[]>("list_content_ideas", { date, contentType });
}

export async function generateDailyContent(date?: string, force = false, useAi = true, contentType: ContentIdea["contentType"] = "tech"): Promise<ContentIdea[]> {
  return invoke<ContentIdea[]>("generate_daily_content", { date, force, useAi, contentType });
}

export async function updateContentStatus(id: string, status: ContentIdea["status"]): Promise<void> {
  await invoke("update_content_status", { id, status });
}

export interface ReportListQuery {
  id?: string;
  dashboardDate?: string;
  startDate?: string;
  endDate?: string;
  project?: string;
  directory?: boolean;
  metadataOnly?: boolean;
  keyword?: string;
}
export async function listReports(query?:ReportListQuery): Promise<ReportRecord[]> {
  return invoke<ReportRecord[]>("list_reports",{query});
}

export async function getReportSources(reportId: string): Promise<ReportSource[]> {
  return invoke<ReportSource[]>("report_sources", { reportId });
}

export type ReportSnapshot = Pick<ReportRecord,"title"|"contentMarkdown"|"aiSummary"|"updatedAt">;
export interface ReportEditorData {
  report: ReportRecord;
  draft?: ReportSnapshot | null;
  candidate?: ReportSnapshot | null;
  versions: ReportSnapshot[];
}

export function reportEditorData(id:string) {
  return invoke<ReportEditorData>("report_editor_data",{ id });
}

export function saveReportDraft(id:string,draft:ReportSnapshot|null) {
  return invoke<void>("save_report_draft",{id,draft});
}

export async function generateReport(reportType: ReportRecord["reportType"], referenceDate: string, project?: string): Promise<ReportRecord> {
  return invoke<ReportRecord>("generate_report", { reportType, referenceDate, project });
}

export async function backfillHistoricalReports(): Promise<HistoricalReportSummary> {
  return invoke<HistoricalReportSummary>("backfill_historical_reports");
}

export async function getDailyActivity(startDate: string, endDate: string, project?:string, refresh=true): Promise<DailyActivity[]> {
  return invoke<DailyActivity[]>("daily_activity", { startDate, endDate, project, refresh });
}

export async function getHistoryCoverage(): Promise<HistoryCoverage> {
  return invoke<HistoryCoverage>("history_coverage");
}

export async function saveReport(report: ReportRecord, reviewed?: string): Promise<ReportRecord> {
  return invoke<ReportRecord>("save_report", { report, reviewed });
}

export async function setReportLocked(id:string,locked:boolean,expected?:string):Promise<ReportRecord> {
  return invoke<ReportRecord>("set_report_locked",{id,locked,expected});
}

export async function listKnowledge(): Promise<KnowledgeItem[]> {
  return invoke<KnowledgeItem[]>("list_knowledge");
}

export async function syncKnowledge(): Promise<KnowledgeSyncSummary> {
  return invoke<KnowledgeSyncSummary>("sync_knowledge");
}

export async function saveKnowledge(item: KnowledgeItem): Promise<KnowledgeItem> {
  return invoke<KnowledgeItem>("save_knowledge", { item });
}

export async function deleteKnowledge(id: string): Promise<void> {
  await invoke("delete_knowledge", { id });
}

export async function listKnowledgeVersions(knowledgeId: string): Promise<KnowledgeVersion[]> {
  return invoke<KnowledgeVersion[]>("list_knowledge_versions", { knowledgeId });
}

export async function listKnowledgeCodexJobs(knowledgeId?: string): Promise<KnowledgeCodexJob[]> {
  return invoke<KnowledgeCodexJob[]>("list_knowledge_codex_jobs", { knowledgeId });
}

export async function startKnowledgeCodexJob(knowledgeId: string, repositoryPath: string, instruction = ""): Promise<KnowledgeCodexJob> {
  return invoke<KnowledgeCodexJob>("start_knowledge_codex_job", { knowledgeId, repositoryPath, instruction });
}

export async function getAiStatus(): Promise<AiStatus> {
  return invoke<AiStatus>("ai_status");
}

export async function saveDeepSeekKey(key: string): Promise<void> {
  await invoke("save_deepseek_key", { key });
}

export async function clearDeepSeekKey(): Promise<void> {
  await invoke("clear_deepseek_key");
}

export async function saveAiModels(models:AiFeatureModels): Promise<AiFeatureModels> {
  return invoke<AiFeatureModels>("save_ai_models", {models});
}

export async function testDeepSeek(model?:string): Promise<string> {
  return invoke<string>("test_deepseek", {model});
}

export interface GomokuAiMove { index: number | null; model: string; notice?: string | null }
export async function getGomokuDeepSeekMove(board: number[], player: 1 | 2): Promise<GomokuAiMove> {
  return backgroundRequest(() => invoke<GomokuAiMove>("gomoku_deepseek_move", { board, player }));
}

export async function translateText(text: string, direction: TranslationDirection): Promise<TranslationCandidate[]> {
  return invoke<TranslationCandidate[]>("translate_text", { text, direction });
}

export async function translateError(text: string): Promise<ErrorTranslation> {
  return invoke<ErrorTranslation>("translate_error", { text });
}

export async function summarizeReportWithAi(id: string): Promise<string> {
  return invoke<string>("refine_report_with_ai", { id });
}

export async function askKnowledge(question: string, project?: string): Promise<KnowledgeAnswer> {
  return invoke<KnowledgeAnswer>("ask_knowledge", { question, project });
}

export async function listTestProjects(): Promise<TestProject[]> {
  return invoke<TestProject[]>("list_test_projects");
}

export async function getTestProject(projectPath: string): Promise<TestProject> {
  return invoke<TestProject>("get_test_project", { projectPath });
}

export function syncDynamicTestMenus(projectPath: string, source: string) {
  return invoke<number>("sync_dynamic_test_menus", { projectPath, source });
}

export async function listTestMenus(projectPath?: string): Promise<TestMenu[]> {
  return invoke<TestMenu[]>("list_test_menus", { projectPath: projectPath || null });
}

export async function recommendTestsFromGit(projectPath?: string): Promise<TestRecommendation[]> {
  return invoke<TestRecommendation[]>("recommend_tests_from_git", { projectPath: projectPath || null });
}

export async function listTestRuns(menuId?: string, projectPath?: string, summary = false, compact = false): Promise<TestRun[]> {
  return invoke<TestRun[]>("list_test_runs", { menuId, projectPath: projectPath || null, ...(compact ? { compact:true } : {}), ...(summary ? { summary:true } : {}) });
}

export async function readTestReport(path: string): Promise<string> {
  return invoke<string>("read_test_report", { path });
}

export async function startTestRun(options: StartTestOptions): Promise<TestRun> {
  return invoke<TestRun>("start_test_run", { options });
}

export async function getTestRun(runId: string): Promise<TestRun> {
  return invoke<TestRun>("get_test_run", { runId });
}

export async function cancelTestRun(runId: string): Promise<TestRun> {
  return invoke<TestRun>("cancel_test_run", { runId });
}

export async function listTestScenarios(projectPath: string, menuId: string, mode: TestMode, testSuiteId?: TestSuite["id"]): Promise<TestScenario[]> {
  return invoke<TestScenario[]>("list_test_scenarios", { projectPath, menuId, mode, testSuiteId: testSuiteId || null });
}

export async function listTestSuites(projectPath: string, menuId: string): Promise<TestSuite[]> {
  return invoke<TestSuite[]>("list_test_suites", { projectPath, menuId });
}

export async function startTestCaseGeneration(projectPath: string, menuId: string): Promise<TestCaseGenerationJob> {
  return invoke<TestCaseGenerationJob>("start_test_case_generation", { projectPath, menuId });
}

export async function getTestCaseGeneration(jobId: string): Promise<TestCaseGenerationJob> {
  return invoke<TestCaseGenerationJob>("get_test_case_generation", { jobId });
}

export async function listTestCaseGenerations(): Promise<TestCaseGenerationJob[]> {
  return invoke<TestCaseGenerationJob[]>("list_test_case_generations");
}

export async function preflightTest(options: StartTestOptions): Promise<TestPreflight> {
  return invoke<TestPreflight>("preflight_test", { options });
}

export async function readTestArtifact(runId: string, path: string): Promise<string> {
  return invoke<string>("read_test_artifact", { runId, path });
}

export async function exportTestReportPdf(runId: string): Promise<string> {
  return invoke<string>("export_test_report_pdf", { runId });
}

export async function exportTestReportMarkdown(runId: string): Promise<string> {
  return invoke<string>("export_test_report_markdown", { runId });
}

export async function getExistingTestReportPdf(runId: string): Promise<string | null> {
  return invoke<string | null>("get_existing_test_report_pdf", { runId });
}

export async function openTestReportPdf(path: string): Promise<void> {
  await invoke("open_test_report_pdf", { path });
}

export async function syncFeatureParity(): Promise<ParitySyncSummary> {
  return invoke<ParitySyncSummary>("sync_feature_parity");
}

export async function listFeatureParity(): Promise<FeatureParity[]> {
  return invoke<FeatureParity[]>("list_feature_parity");
}

export async function saveFeatureParityReview(review: Pick<FeatureParity, "id" | "parityStatus" | "intentionalDifference" | "manuallyConfirmed">): Promise<void> {
  await invoke("save_feature_parity_review", { review });
}

export async function scanToolchains(): Promise<ToolchainInventory> {
  return invoke<ToolchainInventory>("scan_toolchains");
}

export async function listToolchains(): Promise<ToolchainInventory> {
  return invoke<ToolchainInventory>("list_toolchains");
}

export async function ensureWeeklyAudit(): Promise<WeeklyAudit | null> {
  return invoke<WeeklyAudit | null>("ensure_weekly_audit");
}

export async function runWeeklyAudit(): Promise<WeeklyAudit> {
  return invoke<WeeklyAudit>("run_weekly_audit");
}

export async function listWeeklyAudits(): Promise<WeeklyAudit[]> {
  return invoke<WeeklyAudit[]>("list_weekly_audits");
}

export async function listLocalVideos(): Promise<VideoItem[]> {
  return invoke<VideoItem[]>("list_local_videos");
}

export async function readVideoCover(path: string): Promise<string> {
  return invoke<string>("read_video_cover", { path });
}

export async function openLocalVideo(path: string): Promise<void> {
  await invoke("open_local_video", { path });
}

export async function revealLocalVideo(path: string): Promise<void> {
  await invoke("reveal_local_video", { path });
}

export async function getVideoProjectDetails(path: string): Promise<VideoProjectDetails> {
  return invoke<VideoProjectDetails>("video_project_details", { path });
}

export async function syncVideoPipeline(): Promise<VideoPipelineSummary> {
  return invoke<VideoPipelineSummary>("sync_video_pipeline");
}

export async function listVideoJobs(): Promise<VideoJob[]> {
  return invoke<VideoJob[]>("list_video_jobs");
}

export async function saveVideoJobType(id: string, videoType: VideoJob["videoType"]): Promise<void> {
  await invoke("save_video_job_type", { selection: { id, videoType } });
}

export async function listVideoPublishRecords(): Promise<VideoPublishRecord[]> {
  return invoke<VideoPublishRecord[]>("list_video_publish_records");
}

export async function saveVideoPublishRecord(record: SaveVideoPublishRecord): Promise<void> {
  await invoke("save_video_publish_record", { record });
}

export async function getContentVideoJob(ideaId: string): Promise<VideoJob | null> {
  return invoke<VideoJob | null>("content_video_job", { ideaId });
}

export async function startContentVideoJob(ideaId: string): Promise<VideoJob> {
  return invoke<VideoJob>("start_content_video_job", { ideaId });
}

export async function revealLocalFile(path: string): Promise<void> {
  await invoke("reveal_local_file", { path });
}

export async function listWorkSessions(startDate: string, endDate: string, refresh = true): Promise<WorkSession[]> {
  return invoke<WorkSession[]>("list_work_sessions", { startDate, endDate, refresh });
}

export async function getWorkSummary(startDate: string, endDate: string, refresh = true, project?:string): Promise<WorkSummary> {
  return invoke<WorkSummary>("work_summary", { startDate, endDate, refresh, project });
}

export async function saveWorkSession(session: WorkSession): Promise<WorkSession> {
  return invoke<WorkSession>("save_work_session", { session });
}

export async function deleteWorkSession(id: string): Promise<void> {
  await invoke("delete_work_session", { id });
}

export async function getWorkTimeSettings(): Promise<WorkTimeSettings> {
  return invoke<WorkTimeSettings>("work_time_settings");
}

export async function saveWorkTimeSettings(gapMinutes: number): Promise<WorkTimeSettings> {
  return invoke<WorkTimeSettings>("save_work_time_settings", { gapMinutes });
}
