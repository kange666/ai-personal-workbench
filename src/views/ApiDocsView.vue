<script setup lang="ts">
import OperationNotice from "../components/OperationNotice.vue";
import { computed, onBeforeUnmount, onMounted, reactive, ref, watch } from "vue";
import ApiSyncPanel from "../components/ApiSyncPanel.vue";
import { onBeforeRouteLeave, useRoute, useRouter } from "vue-router";
import { confirmAction } from "../utils/confirm";
import { apiTestDefault, paginationDefault } from "../utils/apiTestDefaults";
import { observeApiUpdates, readApiUpdates, saveApiUpdates, type ApiUpdateState } from "../utils/apiDocUpdates";
import {
  clearApiTestToken,
  apiProjectLink, backgroundRequest, setApiFavorite, type ApiSyncSelection,
  apiSyncCheck, type ApiSyncIssue,
  executeApiEndpointTest,
  getApiCodeTemplate,
  getApiEndpoint,
  getApiTagExport,
  getApiTestConfig,
  getApifoxCredentialStatus,
  isTauriRuntime,
  listApiEndpoints,
  listApiSources,
  previewApiEndpointTest,
  removeApiSource,
  renderApiEndpointRequestCode,
  renderApiEndpointMarkdown,
  saveApiCodeTemplate,
  saveApiSource,
  saveApiTestConfig,
  syncAllApiSources,
  syncApiSource,
  type ApiEndpointDetail,
  type ApiEndpointSummary,
  type ApiCodeTemplate,
  type ApiSource,
  type ApiTagExport,
  type ApiTestPreview,
  type ApiTestConfigUpdate,
  type ApiTestResult,
  type ApifoxCredentialStatus,
} from "../services/backend";

type JsonObject = Record<string, unknown>;
interface SchemaRow { name:string; type:string; required:boolean; description:string; example:string }
interface ApiTreeNode { key:string; name:string; children:ApiTreeNode[]; endpoints:ApiEndpointSummary[]; count:number }
interface ApiTreeRow { kind:"group"|"endpoint"; key:string; name:string; depth:number; count:number; expanded:boolean; tagPath?:string; item?:ApiEndpointSummary }

const route = useRoute();
const router = useRouter();
const credential = ref<ApifoxCredentialStatus>({ configured:false, source:"未配置" });
const sources = ref<ApiSource[]>([]);
const selectedSourceId = ref("");
const endpoints = ref<ApiEndpointSummary[]>([]);
const apiUpdates=ref<Record<string,ApiUpdateState>>({});
function trackApiUpdates(sourceId:string,items:ApiEndpointSummary[]) {
  const state=observeApiUpdates(apiUpdates.value[sourceId] ?? readApiUpdates(sourceId),items);
  apiUpdates.value[sourceId]=state;saveApiUpdates(sourceId,state);
}
function markApiUpdatesRead(items:ApiEndpointSummary[]) {
  const state=apiUpdates.value[selectedSourceId.value];
  if(!state) return;
  items.forEach(item=>delete state.unread[item.id]);
  saveApiUpdates(selectedSourceId.value,state);
}
function endpointUpdate(item?:ApiEndpointSummary) { return item && apiUpdates.value[item.sourceId]?.unread[item.id]; }
const unreadFolderCounts = computed(() => {
  const folders = new Map<string, number>();
  for (const item of endpoints.value) {
    if (!endpointUpdate(item)) continue;
    for (const key of endpointFolderKeys(item)) folders.set(key, (folders.get(key) ?? 0) + 1);
  }
  return folders;
});
const selected = ref<ApiEndpointDetail | null>(null);
const loading = ref(false);
const detailLoading = ref(false);
const syncingSourceId = ref("");
const syncingAll = ref(false);
const message = ref("");
const error = ref("");
const syncAttempt = ref(0);
const retrySyncId = ref("");
// 只重试当前项目刚失败的普通同步。切换项目、读取失败或确认移除时不复用同步操作。
watch([selectedSourceId,error], ([id,reason]) => {
  if (id !== retrySyncId.value || reason) retrySyncId.value="";
}, {flush:"sync"});
const query = ref("");
const projectSwitchOpen = ref(false);
const projectSwitchRef = ref<HTMLElement|null>(null);
const expandedTreeKeys = ref(new Set<string>());
const locationKey = "workbench-api-doc-location-v1";
let navigationVersion = 0;
let disposed = false;
// 下一个页面的脚本尚在加载时，旧页面可能仍然挂载。此时迟到的请求不能再改写地址。
let leavingFor="";
const currentPage=()=>!disposed && !leavingFor && route.path==="/api-docs";
onBeforeRouteLeave(to=>{
  leavingFor=to.fullPath;
  navigationVersion++;
  loadingVersion++;
});
function resumeIfCancelled(path:string) {
  if(disposed || !leavingFor || path!==leavingFor) return;
  leavingFor="";
  if(loading.value || detailLoading.value) void load();
}
const removeAfter=router.afterEach((to,_from,failure)=>{
  if(failure) resumeIfCancelled(to.fullPath);
});
const removeError=router.onError((_error,to)=>resumeIfCancelled(to.fullPath));

function lastSourceId(): string {
  try { return localStorage.getItem(locationKey) ?? ""; }
  catch { return ""; }
}

function rememberSource(id: string) {
  try { localStorage.setItem(locationKey, id); }
  catch { /* 本机存储不可用时仍允许浏览。 */ }
}

function savedLocation(sourceId: string): { endpoint: string; folders: string[] } | null {
  try {
    const saved = JSON.parse(localStorage.getItem(`${locationKey}:${sourceId}`) ?? "null");
    if (typeof saved?.endpoint !== "string" || !Array.isArray(saved.folders)) return null;
    return { endpoint: saved.endpoint, folders: saved.folders.filter((key: unknown) => typeof key === "string") };
  } catch { return null; }
}

function rememberLocation() {
  const sourceId = selectedSourceId.value;
  if (!sourceId || disposed || (selected.value && selected.value.sourceId !== sourceId)) return;
  try {
    localStorage.setItem(`${locationKey}:${sourceId}`, JSON.stringify({
      endpoint: selected.value?.id ?? "",
      folders: [...expandedTreeKeys.value],
    }));
    rememberSource(sourceId);
  } catch { /* 本机存储不可用时仍允许浏览。 */ }
}
const configOpen = ref(false);
const settingsLoading = ref(false);
let settingsVersion=0;
const savingSettings=ref(false);
const settingsReadError=ref("");
watch(configOpen,open=>{
  if(!open){ settingsVersion++; testConfig.token=""; settingsLoading.value=false; }
},{flush:"sync"});
const config = reactive({ id:"", externalProjectId:"", apifoxProjectName:"" });
const testTokenConfigured = ref(false);
const testConfig = reactive<ApiTestConfigUpdate>({ sourceId:"", baseUrl:"", tokenHeader:"Authorization", token:"" });
const testingEndpointId = ref("");
const testResult = ref<ApiTestResult|null>(null);
const testResponseWarning = computed(() => {
  const result = testResult.value;
  if (!result) return "";
  const isHtml = result.contentType.toLowerCase().includes("text/html") ||
    (typeof result.responseData === "string" && /^\s*(<!doctype html|<html[\s>])/i.test(result.responseData));
  const responses = asObject(selected.value?.document.responses);
  const response = asObject(responses[String(result.status)] ?? responses[`${Math.floor(result.status / 100)}XX`] ?? responses.default);
  if (isHtml && !("text/html" in asObject(response.content))) {
    return "收到的是 HTML 页面，尚未确认取得预期接口数据。请检查项目请求基地址是否包含 API 前缀，以及登录或代理配置。";
  }
  return "";
});
const testPreviewOpen = ref(false);
const testPreviewLoading = ref(false);
const testPreview = ref<ApiTestPreview|null>(null);
watch(()=>selected.value?.id,()=>{
  testPreviewOpen.value=false;
  testPreview.value=null;
  testResult.value=null;
  testPreviewError.value="";
});
const testPreviewUrl = ref("");
interface TestParameterRow { name:string; location:string; type:string; description:string; required:boolean; checked:boolean; value:string; disabled:boolean }
const testParameters = ref<TestParameterRow[]>([]);
const selectableParameters = computed(() => testParameters.value.filter(row=>!row.disabled));
const allTestParametersSelected = computed(() => selectableParameters.value.length>0 && selectableParameters.value.every(row=>row.checked));
function selectAllTestParameters(event:Event) { const checked=(event.target as HTMLInputElement).checked; selectableParameters.value.forEach(row=>row.checked=row.required || checked); }
function createTestParameters(document:JsonObject):TestParameterRow[] {
  const rows:TestParameterRow[]=[];
  function add(name:string, location:string, schema:JsonObject, required:boolean, description:string) {
    const type=asText(schema.type) || (schema.properties ? "object" : schema.items ? "array" : "string");
    const sensitive=location!=="body" && /authorization|token|apikey|password|secret|cookie|session/i.test(name.replace(/[-_]/g,""));
    required=required || location==="path";
    const disabled=sensitive || schema.readOnly===true;
    const checked=!disabled && (required || paginationDefault(name)!==undefined);
    const initial=checked ? apiTestDefault(schema,name) : "";
    rows.push({name,location,type,required,description,checked,value:typeof initial==="string" ? initial : JSON.stringify(initial) ?? "",disabled});
  }
  for(const item of asArray(document.parameters)) { const param=asObject(item); add(asText(param.name),asText(param.in),asObject(param.schema),param.required===true,asText(param.description)); }
  const requestBody=asObject(document.requestBody), content=asObject(requestBody.content);
  const definition=asObject(content["application/json"] ?? content["application/x-www-form-urlencoded"] ?? Object.values(content)[0]);
  const schema=asObject(definition.schema), properties=asObject(schema.properties);
  if(Object.keys(properties).length) for(const [name,value] of Object.entries(properties)) add(name,"body",asObject(value),asArray(schema.required).includes(name),asText(asObject(value).description));
  else if(Object.keys(content).length) add("$body","body",schema,requestBody.required===true,"完整请求体；对象或数组请填写 JSON");
  return rows;
}
function selectedTestValues() {
  return testParameters.value.filter(row=>row.checked && !row.disabled).map(row=>{
    if(row.required && !row.value.trim()) throw new Error(`请填写必填参数 ${row.name}。`);
    let value:unknown=row.value;
    if(row.value.trim() && ["integer","number","boolean","object","array"].includes(row.type)) {
      try { value=JSON.parse(row.value); } catch { if(row.required) throw new Error(`参数 ${row.name} 不是有效的 ${row.type} 值。`); }
      const valid=row.type==="integer" ? Number.isSafeInteger(value) : row.type==="number" ? typeof value==="number" && Number.isFinite(value) : row.type==="boolean" ? typeof value==="boolean" : row.type==="array" ? Array.isArray(value) : value!==null && typeof value==="object" && !Array.isArray(value);
      if(!valid && row.required) throw new Error(`参数 ${row.name} 应为 ${row.type} 类型。`);
      if(!valid) value=row.value;
    }
    return {name:row.name,location:row.location,value};
  });
}
const testRequestUrl = computed(() => {
  let template=testPreviewUrl.value;
  const query=new URLSearchParams();
  for(const row of testParameters.value.filter(row=>row.checked && !row.disabled)) {
    if(row.location==="path") template=template.replaceAll(`{${row.name}}`,encodeURIComponent(row.value));
    if(row.location==="query") query.append(row.name,row.value);
  }
  return template+(query.size ? `${template.includes("?") ? "&" : "?"}${query}` : "");
});
const testPreviewConfirmed = ref(false);
const testPreviewError = ref("");
const tagExportOpen = ref(false);
const tagExportLoading = ref(false);
const tagExportVersion = ref<"3.0"|"3.1">("3.0");
const tagExport = reactive<ApiTagExport>({ sourceId:"", tagPath:"", openapiUrl:"", endpointCount:0, available:false });
const codeTemplate = reactive<ApiCodeTemplate>({ sourceId:"", client:"request", functionPrefix:"_", importPath:"", includeImport:false, typescript:false });

function asObject(value:unknown):JsonObject { return value && typeof value === "object" && !Array.isArray(value) ? value as JsonObject : {}; }
function asArray(value:unknown):unknown[] { return Array.isArray(value) ? value : []; }
function asText(value:unknown):string { return typeof value === "string" ? value : ""; }
function asBoolean(value:unknown):boolean { return value === true; }
function pretty(value:unknown):string { return value === undefined ? "" : typeof value === "string" ? value : JSON.stringify(value,null,2); }
const activeSource = computed(() => sources.value.find(item=>item.id===selectedSourceId.value) || null);
function sourceName(item?:ApiSource|null) { return item?.apifoxProjectName || item?.documentTitle || (item ? `Apifox ${item.externalProjectId}` : "请选择 Apifox 项目"); }
const allSources = ref(false);
const method = ref("");
const category = ref("");
const moduleFilter = ref("");
const moduleOptions = computed(() => {
  const labels=new Map<string,string>();
  for(const item of endpoints.value){
    if(!item.moduleId || labels.has(item.moduleId)) continue;
    labels.set(item.moduleId,item.tags[0]?.split("/")[0] || "模块 "+item.moduleId);
  }
  return [...labels].sort((a,b)=>a[1].localeCompare(b[1],"zh-CN"));
});
const moduleTitle = computed(() => moduleOptions.value.find(([id]) => id === moduleFilter.value)?.[1] || "全部模块");
const limit = ref(250);
const matches = ref<ApiEndpointSummary[]>([]);
const searching = ref(false);
const searchError = ref("");
const historyOpen = ref(false);
const historyEndpoint = ref<string>();
const historyIssue = ref("");
const revision = ref(0);
const projectPath = ref("");
const linkedSource = ref("");
const tagExportPart = ref(1);
const syncBusy = computed(() => syncingAll.value || !!syncingSourceId.value);
const crossSearch = computed(() => allSources.value && !!query.value.trim());
const tagExportUrl = computed(() => tagExport.openapiUrl.replace(/([?&]version=)[^&]+/,`$1${tagExportVersion.value}`)
    + ((tagExport.parts || 1)>1 ? "&part="+tagExportPart.value : ""));
const recentKey = "astrion.api.recent";
function recentIds(): string[] {
  try {
    const value = JSON.parse(localStorage.getItem(recentKey) || "[]");
    if (Array.isArray(value)) return value.filter(item => typeof item==="string").slice(0,100);
  } catch { /* 最近打开记录可选。 */ }
  return [];
}
const recent = ref(recentIds());
function noteVisit(id:string) {
  recent.value = [id, ...recent.value.filter(item=>item!==id)].slice(0,100);
  try { localStorage.setItem(recentKey,JSON.stringify(recent.value)); } catch { /* 不影响本次查看。 */ }
}
const filtered = computed(() => {
  const keys=query.value.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const visible = keys.length ? (() => {
    const result=new Map<string,ApiEndpointSummary>();
    for(const item of endpoints.value) {
      const text=[item.method,item.title,item.path,item.description,item.operationId,...item.tags,item.remoteId].join(" ").toLowerCase();
      if(keys.every(key=>text.includes(key))) result.set(item.id,item);
    }
    for (const item of matches.value) result.set(item.id,item);
    return [...result.values()];
  })() : endpoints.value;
  const list = visible.filter(item => {
    if (!crossSearch.value && moduleFilter.value && item.moduleId!==moduleFilter.value) return false;
    if (method.value && item.method!==method.value) return false;
    if (category.value==="favorite") return item.favorite;
    if (category.value==="recent") return recent.value.includes(item.id);
    if (category.value==="changed") return item.changed;
    if (category.value==="unread") return Boolean(endpointUpdate(item));
    if (category.value==="updated") return Date.now()-Date.parse(item.updatedAt)<7*86400000;
    return true;
  });
  if (category.value==="recent") list.sort((a,b)=>recent.value.indexOf(a.id)-recent.value.indexOf(b.id));
  if (category.value==="updated") list.sort((a,b)=>b.updatedAt.localeCompare(a.updatedAt));
  return list;
});
let searchVersion=0;
watch([query, allSources, selectedSourceId, revision], (_, __, cleanup) => {
  const version=++searchVersion;
  const text=query.value.trim();
  const sourceId=crossSearch.value ? "" : selectedSourceId.value;
  matches.value=[];
  searchError.value="";
  searching.value=Boolean(text && (sourceId || crossSearch.value) && isTauriRuntime());
  if (!searching.value) return;
  const timer=setTimeout(async () => {
    try {
      const rows=await backgroundRequest(()=>listApiEndpoints(sourceId,{query:text,method:"",tag:""}));
      if (version===searchVersion && !disposed) matches.value=rows;
    } catch (cause) {
      if (version===searchVersion && !disposed) searchError.value="字段搜索失败，暂时只显示当前项目的基本信息匹配。"+String(cause);
    } finally { if (version===searchVersion) searching.value=false; }
  },190);
  cleanup(()=>clearTimeout(timer));
});
watch([category,moduleFilter,method,allSources,query,selectedSourceId],()=>{ limit.value=250; });
watch([selectedSourceId,crossSearch],()=>{ moduleFilter.value=""; });
watch(moduleOptions,options=>{
  if (!options.some(([id])=>id===moduleFilter.value)) moduleFilter.value="";
});
// 清单已确认存在、详情尚未取全的记录单独列出，不计入可执行的接口数量。
type IncompleteApi = ApiSyncIssue & { sourceId: string };
const incomplete = ref<IncompleteApi[]>([]);
const gapError = ref("");
let gapRead=0;
watch([sources,selectedSourceId,crossSearch],async()=>{
  const version=++gapRead;
  incomplete.value=[];
  gapError.value="";
  const candidates=sources.value.filter(item=>["partial","stale","error"].includes(item.syncStatus)
    && (crossSearch.value || selectedSourceId.value===item.id));
  const entries:IncompleteApi[]=[];
  for (const source of candidates) {
    if(disposed || version!==gapRead) return;
    try{
      const check=await backgroundRequest(()=>apiSyncCheck(source.id));
      for(const issue of check?.failed || []) entries.push({...issue,sourceId:source.id});
    }catch{
      if(version===gapRead)gapError.value="部分待补全记录读取失败，请查看同步详情。";
    }
  }
  if(!disposed && version===gapRead) incomplete.value=entries;
});
const incompleteResults=computed(()=>{
  if(category.value) return [];
  const words=query.value.toLowerCase().trim().split(/\s+/).filter(Boolean);
  return incomplete.value.filter(item=>{
    if(method.value && item.method!==method.value) return false;
    if(moduleFilter.value && moduleFilter.value!==item.module) return false;
    if(!words.length) return true;
    const text=[item.id,item.label,item.fieldNames].join(" ").toLowerCase();
    return words.every(word=>text.includes(word));
  });
});
function openIssue(item:IncompleteApi) {
  if(item.sourceId===selectedSourceId.value) historyFor(undefined,item.id);
  else void router.push({path:"/api-docs",query:{source:item.sourceId,issue:item.id,history:"1"}});
}
function historyFor(id?:string,issue="") {
  historyIssue.value=issue;
  historyEndpoint.value=id;
  historyOpen.value=true;
}
async function openChange(id:string) {
  const found=endpoints.value.find(item=>item.id===id);
  historyOpen.value=false;
  if (found) await selectTreeEndpoint(found);
  else error.value="本地已无此接口，仍可在同步详情查看变更记录。";
}
async function toggleFavorite(item:ApiEndpointDetail) {
  const favorite=!item.favorite;
  try {
    await setApiFavorite(item.id,favorite);
    for (const row of [selected.value,...endpoints.value,...matches.value]) if (row?.id===item.id) row.favorite=favorite;
  } catch (cause) { error.value=String(cause); }
}
async function bindProject() {
  try {
    linkedSource.value=await apiProjectLink(projectPath.value,selectedSourceId.value) || "";
    message.value="项目资产已关联当前接口文档。";
  } catch (cause) { error.value=String(cause); }
}
function sourceLabel(id:string) { return sourceName(sources.value.find(source=>source.id===id)); }

function endpointFolders(item:ApiEndpointSummary):string[] {
  const folder=item.tags[0]?.trim() || "未分组";
  return folder.split(/[\\/›>]+/).map(value=>value.trim()).filter(Boolean);
}
function endpointFolderKeys(item:ApiEndpointSummary):string[] {
  const keys:string[]=[];
  endpointFolders(item).reduce((prefix,name) => {
    const key=prefix ? `${prefix}/${name}` : name;
    keys.push(key);
    return key;
  },"");
  return keys;
}
function buildEndpointTree(items:ApiEndpointSummary[]):ApiTreeNode[] {
  const roots:ApiTreeNode[]=[];
  for(const item of items) {
    let nodes=roots;
    let prefix="";
    let leaf:ApiTreeNode|undefined;
    for(const name of endpointFolders(item)) {
      const key=prefix ? `${prefix}/${name}` : name;
      let node=nodes.find(value=>value.key===key);
      if(!node) { node={key,name,children:[],endpoints:[],count:0};nodes.push(node); }
      leaf=node;
      nodes=node.children;
      prefix=key;
    }
    leaf?.endpoints.push(item);
  }
  const finalize=(nodes:ApiTreeNode[]):number => nodes.reduce((total,node) => {
    node.children.sort((a,b)=>a.name.localeCompare(b.name,"zh-CN"));
    node.endpoints.sort((a,b)=>a.title.localeCompare(b.title,"zh-CN") || a.path.localeCompare(b.path));
    node.count=node.endpoints.length+finalize(node.children);
    return total+node.count;
  },0);
  roots.sort((a,b)=>a.name.localeCompare(b.name,"zh-CN"));
  finalize(roots);
  return roots;
}
const endpointTree = computed(() => buildEndpointTree(filtered.value));
const forceExpandTree = computed(() => Boolean(query.value.trim() || method.value || category.value || moduleFilter.value));
const treeRows = computed<ApiTreeRow[]>(() => {
  const rows:ApiTreeRow[]=[];
  if(crossSearch.value || category.value==="recent" || category.value==="updated") {
    return filtered.value.map(item=>({kind:"endpoint",key:"endpoint:"+item.id,name:item.title,depth:0,count:0,expanded:false,item}));
  }
  const append=(nodes:ApiTreeNode[],depth:number) => {
    for(const node of nodes) {
      const expanded=forceExpandTree.value || expandedTreeKeys.value.has(node.key);
      rows.push({kind:"group",key:`group:${node.key}`,name:node.name,depth,count:node.count,expanded,tagPath:node.key});
      if(!expanded) continue;
      append(node.children,depth+1);
      for(const item of node.endpoints) rows.push({kind:"endpoint",key:`endpoint:${item.id}`,name:item.title,depth:depth+1,count:0,expanded:false,item});
    }
  };
  append(endpointTree.value,0);
  return rows;
});
function expandEndpointPath(item?:ApiEndpointSummary|null) {
  if(!item) return;
  const next=new Set(expandedTreeKeys.value);
  endpointFolderKeys(item).forEach(key=>next.add(key));
  expandedTreeKeys.value=next;
}
function toggleTreeGroup(row:ApiTreeRow) {
  const key=row.key.replace(/^group:/,"");
  const next=new Set(expandedTreeKeys.value);
  if(next.has(key) && !forceExpandTree.value) next.delete(key); else {
    next.add(key);
    markApiUpdatesRead(endpoints.value.filter(item=>endpointFolderKeys(item).includes(key)));
  }
  expandedTreeKeys.value=next;
  rememberLocation();
}
async function selectTreeEndpoint(item?:ApiEndpointSummary) {
  if(!item) return;
  if(item.sourceId!==selectedSourceId.value) {
    const request=navigationVersion+1;
    detailLoading.value=true;
    try {
      await loadEndpoints(item.sourceId,item.id);
    } catch(cause) { if(request===navigationVersion) error.value=String(cause); }
    finally { if(request===navigationVersion) detailLoading.value=false; }
  } else await selectEndpoint(item);
  if(selected.value?.id===item.id && !error.value) { markApiUpdatesRead([item]); noteVisit(item.id); }
}
const parameters = computed(() => asArray(asObject(selected.value?.document).parameters).map(value=>asObject(value)));
const requestBody = computed(() => asObject(asObject(selected.value?.document).requestBody));
const requestContent = computed(() => Object.entries(asObject(requestBody.value.content)).map(([contentType,value])=>({contentType,body:asObject(value)})));
const responses = computed(() => Object.entries(asObject(asObject(selected.value?.document).responses)).map(([status,value])=>({status,response:asObject(value)})));
const securityNames = computed(() => [...new Set(asArray(asObject(selected.value?.document).security).flatMap(value=>Object.keys(asObject(value))))]);
const warnings = computed(() => asArray(asObject(selected.value?.document).warnings).map(asText).filter(Boolean));

function schemaType(schema:JsonObject):string {
  const kind=asText(schema.type);
  if(kind==="array") return `array<${schemaType(asObject(schema.items))}>`;
  const format=asText(schema.format);
  if(kind) return format ? `${kind}(${format})` : kind;
  if(schema.oneOf) return "oneOf";
  if(schema.anyOf) return "anyOf";
  if(schema.allOf) return "allOf";
  return Object.keys(asObject(schema.properties)).length ? "object" : "未知";
}
function schemaRows(schemaValue:unknown,prefix="",required=false,depth=0):SchemaRow[] {
  if(depth>24) return [];
  const schema=asObject(schemaValue);
  const rows:SchemaRow[]=[];
  if(prefix) rows.push({name:prefix,type:schemaType(schema),required,description:asText(schema.description),example:pretty(schema.example)});
  const requiredNames=new Set(asArray(schema.required).map(asText));
  for(const [name,child] of Object.entries(asObject(schema.properties))) {
    const path=prefix ? `${prefix}.${name}` : name;
    rows.push(...schemaRows(child,path,requiredNames.has(name),depth+1));
  }
  if(schema.items) rows.push(...schemaRows(schema.items,`${prefix}[]`,required,depth+1));
  for(const kind of ["anyOf","oneOf","allOf"]){
    for(const [i,child] of asArray(schema[kind]).entries()){
      const label=kind==="allOf" ? prefix : prefix+"["+kind+" "+(i+1)+"]";
      rows.push(...schemaRows(child,label,required,depth+1).filter(row=>row.name!==prefix));
    }
  }
  return rows;
}
function parameterExample(item:JsonObject) { return pretty(item.example ?? asObject(item.schema).example); }
function responseContents(response:JsonObject) { return Object.entries(asObject(response.content)).map(([contentType,value])=>({contentType,body:asObject(value)})); }
function formatTime(value?:string) { return value ? new Intl.DateTimeFormat("zh-CN",{month:"numeric",day:"numeric",hour:"2-digit",minute:"2-digit"}).format(new Date(value)) : "从未同步"; }
function statusText(value:ApiSource["syncStatus"]) { return ({never:"从未同步",syncing:"正在同步",ready:"同步成功",partial:"部分完成",stale:"使用旧缓存",error:"同步失败"} as Record<string,string>)[value] || value; }

async function loadEndpoints(sourceId:string, preferredEndpointId="", requestedDetail:ApiEndpointDetail|null=null, refreshed?: ApiEndpointSummary[]) {
  if(!currentPage()) return;
  const version = ++navigationVersion;
  const items = refreshed ?? await listApiEndpoints(sourceId);
  if (version !== navigationVersion) return;
  const saved = savedLocation(sourceId);
  const active = items.find(item => item.id === preferredEndpointId)
    ?? items.find(item => item.id === saved?.endpoint)
    ?? items[0];
  let detail:ApiEndpointDetail|null=null;
  let detailError="";
  if (active) {
    try { detail=requestedDetail?.id===active.id ? requestedDetail : await getApiEndpoint(active.id); }
    catch(cause) { detailError="接口详情读取失败，可继续浏览其他接口。"+String(cause); }
  }
  if (version !== navigationVersion) return;
  selectedSourceId.value=sourceId;
  endpoints.value = items;
  selected.value = detail;
  if (!refreshed) trackApiUpdates(sourceId, items);
  const folders = new Set(items.flatMap(endpointFolderKeys));
  expandedTreeKeys.value = new Set(saved?.folders.filter(key => folders.has(key)));
  if (active && active.id !== saved?.endpoint && (active.id === preferredEndpointId || !endpointFolderKeys(active).some(key => unreadFolderCounts.value.has(key)))) {
    expandEndpointPath(active);
  }
  rememberLocation();
  if(detailError) error.value=detailError;
  await router.replace({query:{source:sourceId,endpoint:active?.id}});
}

let loadingVersion=0;
async function load(refreshed?: Map<string, ApiEndpointSummary[]>) {
  if(!isTauriRuntime() || !currentPage()) return;
  const turn=++loadingVersion;
  const navigation=++navigationVersion;
  const requestedEndpoint=String(route.query.endpoint || "");
  const requestedPath=String(route.query.projectPath || "");
  const showHistory=route.query.history==="1";
  const requestedIssue=String(route.query.issue||"");
  loading.value=true; error.value="";
  try {
    const [access,list,binding]=await Promise.all([
      getApifoxCredentialStatus(),listApiSources(),requestedPath ? apiProjectLink(requestedPath) : null
    ]);
    if(disposed || turn!==loadingVersion || navigation!==navigationVersion) return;
    credential.value=access;
    sources.value=list;
    if(requestedPath) { projectPath.value=requestedPath; linkedSource.value=binding || ""; }
    let requestedDetail:ApiEndpointDetail|null=null;
    if(requestedEndpoint) { try { requestedDetail=await getApiEndpoint(requestedEndpoint); } catch { /* 旧链接仍可打开项目。 */ } }
    if(disposed || turn!==loadingVersion || navigation!==navigationVersion) return;
    const sourceId=String(route.query.source || binding || requestedDetail?.sourceId || "");
    const legacyProjectId=String(route.query.project || "");
    const target=sources.value.find(item=>item.id===requestedDetail?.sourceId)
      || sources.value.find(item=>item.id===sourceId)
      || sources.value.find(item=>legacyProjectId && item.projectProfileId===legacyProjectId)
      || (!requestedPath && !legacyProjectId && !sourceId && !requestedEndpoint ? (
        sources.value.find(item=>item.id===selectedSourceId.value)
        || sources.value.find(item=>item.id===lastSourceId())
        || sources.value[0]
      ) : undefined);
    if(target?.id!==selectedSourceId.value) {
      selected.value=null; endpoints.value=[]; expandedTreeKeys.value=new Set();
      historyOpen.value=false; testResult.value=null;
    }
    selectedSourceId.value=target?.id || "";
    if(target) {
      await loadEndpoints(target.id,requestedDetail?.id || requestedEndpoint,requestedDetail,refreshed?.get(target.id));
      if(showHistory && turn===loadingVersion && target.id===selectedSourceId.value) historyFor(undefined,requestedIssue);
      if(requestedEndpoint && !requestedDetail && turn===loadingVersion) error.value="该接口已不存在，已打开所属项目。";
      else if (requestedDetail && !refreshed && !syncBusy.value) noteVisit(requestedDetail.id);
    } else if ((requestedEndpoint || sourceId || legacyProjectId) && !requestedPath) error.value="没有找到对应的接口或项目，请重新选择。";
  } catch(cause) { if(turn===loadingVersion) error.value=String(cause); }
  finally { if(turn===loadingVersion) { loading.value=false; detailLoading.value=false; } }
}

watch(()=>route.fullPath, () => {
  if (disposed || route.path!=="/api-docs") return;
  if ((route.query.endpoint===selected.value?.id || (!selected.value && !!error.value && endpoints.value.some(item=>item.id===route.query.endpoint))) && route.query.source===selectedSourceId.value && !route.query.projectPath && !route.query.history) return;
  if (!route.query.endpoint && !route.query.source && !route.query.projectPath && !route.query.project) return;
  projectPath.value=""; linkedSource.value=""; query.value=""; category.value=""; method.value="";moduleFilter.value="";
  configOpen.value=false; testPreviewOpen.value=false; historyOpen.value=false;
  void load();
});

async function selectSource(item:ApiSource) {
  selectedSourceId.value=item.id; query.value="";error.value="";testResult.value=null;
  category.value="";method.value="";historyOpen.value=false;
  rememberSource(item.id);
  endpoints.value=[]; selected.value=null; expandedTreeKeys.value=new Set();
  detailLoading.value=true;
  try { await loadEndpoints(item.id); }
  catch(cause){if(item.id===selectedSourceId.value) error.value=String(cause);}finally{if(item.id===selectedSourceId.value) detailLoading.value=false;}
}
function selectSourceById(sourceId:string) {
  projectSwitchOpen.value=false;
  const source=sources.value.find(item=>item.id===sourceId);
  if(source && source.id!==selectedSourceId.value) void selectSource(source);
}
function closeProjectSwitch(event:PointerEvent) {
  if(!projectSwitchRef.value?.contains(event.target as Node)) projectSwitchOpen.value=false;
}
async function selectEndpoint(item:ApiEndpointSummary) {
  const version=++navigationVersion;
  error.value="";testResult.value=null;detailLoading.value=true;
  try {
    const detail=await getApiEndpoint(item.id);
    if(version!==navigationVersion) return;
    expandEndpointPath(item);selected.value=detail;rememberLocation();
    await router.replace({query:{source:detail.sourceId,endpoint:item.id}});
  }
  catch(cause){if(version===navigationVersion) error.value=String(cause);}finally{if(version===navigationVersion) detailLoading.value=false;}
}
async function openProjectSettings(source?:ApiSource|null) {
  if(savingSettings.value) return;
  const version=++settingsVersion;
  settingsReadError.value="";
  const target=source || null;
  configOpen.value=true;settingsLoading.value=true;error.value="";message.value="";
  config.id=target?.id || "";
  config.externalProjectId=target?.externalProjectId || "";
  config.apifoxProjectName=target?.apifoxProjectName || target?.documentTitle || "";
  Object.assign(testConfig,{sourceId:target?.id || "",baseUrl:"",tokenHeader:"Authorization",token:""});
  Object.assign(codeTemplate,{sourceId:target?.id || "",client:"request",functionPrefix:"_",importPath:"",includeImport:false,typescript:false});
  testTokenConfigured.value=false;
  if(!target) { settingsLoading.value=false;return; }
  try {
    const [requestConfig,template]=await Promise.all([getApiTestConfig(target.id),getApiCodeTemplate(target.id)]);
    if(version!==settingsVersion || config.id!==target.id) return;
    Object.assign(testConfig,{sourceId:requestConfig.sourceId,baseUrl:requestConfig.baseUrl,tokenHeader:requestConfig.tokenHeader || "Authorization",token:""});
    testTokenConfigured.value=requestConfig.tokenConfigured;
    Object.assign(codeTemplate,template);
  } catch(cause) { if(version===settingsVersion) settingsReadError.value=String(cause); }
  finally { if(version===settingsVersion) settingsLoading.value=false; }
}
async function persistProjectSettings() {
  if(settingsLoading.value || savingSettings.value || settingsReadError.value) return;
  const version=settingsVersion;
  const requestConfig={...testConfig};
  const template={...codeTemplate};
  savingSettings.value=true;settingsLoading.value=true;error.value="";message.value="";
  try {
    const saved=await saveApiSource({id:config.id,externalProjectId:config.externalProjectId,apifoxProjectName:config.apifoxProjectName});
    if(version!==settingsVersion) return;
    config.id=saved.id;
    await Promise.all([
      saveApiTestConfig({...requestConfig,sourceId:saved.id}),
      saveApiCodeTemplate({...template,sourceId:saved.id}),
    ]);
    if(version!==settingsVersion) return;
    configOpen.value=false;message.value=`Apifox 项目“${saved.apifoxProjectName}”设置已保存。`;await load();
    await selectSource(sources.value.find(item=>item.id===saved.id) || saved);
  } catch(cause){if(version===settingsVersion)error.value=String(cause);}
  finally{savingSettings.value=false;if(version===settingsVersion)settingsLoading.value=false;}
}
async function removeSource(item:ApiSource) {
  if(!await confirmAction({ title:"删除 Apifox 项目", message:`确定删除 Apifox 项目“${item.apifoxProjectName || item.externalProjectId}”及其本地接口缓存吗？Apifox 原项目不会删除。`, confirmText:"删除项目", tone:"danger" })) return;
  loading.value=true;error.value="";
  try {
    await removeApiSource(item.id);
    try {
      localStorage.removeItem(`${locationKey}:${item.id}`);
      if (lastSourceId() === item.id) localStorage.removeItem(locationKey);
    } catch { /* 项目已删除，本机存储可能不可用。 */ }
    if(!currentPage()) return;
    configOpen.value=false;message.value="Apifox 项目和本地接口缓存已移除。";selected.value=null;await router.replace({query:{}});await load();
  }
  catch(cause){error.value=String(cause);}finally{loading.value=false;}
}
function retryNotice() {
  const item=activeSource.value;
  if (item && retrySyncId.value===item.id) return syncOne(item);
  return load();
}
async function syncOne(item:ApiSource,selection?:ApiSyncSelection) {
  if(syncBusy.value) return;
  syncAttempt.value++;
  retrySyncId.value="";
  syncingSourceId.value=item.id;error.value="";message.value="";
  try {
    const result=await syncApiSource(item.id,selection);
    message.value=(item.apifoxProjectName || item.externalProjectId)+" "+statusText(result.status)+
      "，新增 "+result.added+"、更新 "+result.updated+"、移除 "+result.removed+"，本地共 "+result.total+" 个接口。";
    await load();
    if(result.status!=="ready" && item.id===selectedSourceId.value) {
      if(result.status!=="partial") {
        error.value=result.error || statusText(result.status);
        if(!selection) retrySyncId.value=item.id;
      }
      historyFor();
    }
  } catch(cause) {
    await load();
    error.value = [String(cause), error.value].filter(Boolean).join("；");
    if(!selection && item.id===selectedSourceId.value) retrySyncId.value=item.id;
  } finally {syncingSourceId.value="";revision.value++;}
}
async function syncAll() {
  if(syncBusy.value) return;
  syncAttempt.value++;
  retrySyncId.value="";
  syncingAll.value=true;error.value="";message.value="";
  try {
    for (const source of sources.value) {
      if (!apiUpdates.value[source.id] && !readApiUpdates(source.id)) {
        trackApiUpdates(source.id, await listApiEndpoints(source.id));
      }
    }
    const results=await syncAllApiSources();
    const failed = results.filter(item => item.status !== "ready");
    const summary = `已同步 ${results.length - failed.length}/${results.length} 个项目。`;
    const issues = failed.map(item => `${item.projectName || item.sourceId}：${item.error || "同步失败"}`);
    message.value = summary;
    const refreshed = new Map<string, ApiEndpointSummary[]>();
    for (const result of results) {
      if (!["ready","partial"].includes(result.status) || !(result.added || result.updated || result.removed)) continue;
      let items: ApiEndpointSummary[];
      try {
        items = await listApiEndpoints(result.sourceId);
      } catch (cause) {
        issues.push(`${result.projectName || result.sourceId}已同步，本地接口列表读取失败：${String(cause)}`);
        continue;
      }
      trackApiUpdates(result.sourceId, items);
      if (result.sourceId === selectedSourceId.value) refreshed.set(result.sourceId, items);
    }
    await load(refreshed);
    if (error.value) issues.push(`刷新当前页面失败：${error.value}`);
    if (issues.length) error.value = [summary, ...issues].join(" ");
  }
  catch(cause){error.value=String(cause);}finally{syncingAll.value=false;revision.value++;}
}
async function copyMarkdown() {
  if(!selected.value) return;
  try { const value=await renderApiEndpointMarkdown(selected.value.id);await navigator.clipboard.writeText(value);message.value="完整 Markdown 接口文档已复制，敏感示例值已遮盖。"; }
  catch(cause){error.value=String(cause);}
}
async function copyRequestCode() {
  if(!selected.value) return;
  try { const value=await renderApiEndpointRequestCode(selected.value.id);await navigator.clipboard.writeText(value);message.value="接口请求函数代码已复制。"; }
  catch(cause){error.value=String(cause);}
}
async function copyPath() {
  if(!selected.value) return;
  try { await navigator.clipboard.writeText(selected.value.path);message.value="接口路径已复制。"; }
  catch(cause){error.value=String(cause);}
}
async function clearTestToken() {
  const version=settingsVersion;
  if(!testConfig.sourceId) return;
  settingsLoading.value=true;error.value="";
  try { const value=await clearApiTestToken(testConfig.sourceId);if(version!==settingsVersion)return;testTokenConfigured.value=value.tokenConfigured;testConfig.token="";message.value="接口测试 Token 已清除。"; }
  catch(cause){if(version===settingsVersion)error.value=String(cause);}finally{if(version===settingsVersion)settingsLoading.value=false;}
}
async function runEndpointTest() {
  if(!selected.value) return;
  const endpoint=selected.value;
  testPreviewLoading.value=true;testResult.value=null;error.value="";message.value="";testPreviewConfirmed.value=false;testPreviewError.value="";
  try {
    const value=await previewApiEndpointTest(endpoint.id);
    if(selected.value?.id!==endpoint.id) return;
    testPreview.value=value;testPreviewUrl.value=value.urlTemplate;testParameters.value=createTestParameters(asObject(endpoint.document));
    const configuredHeaders=Object.keys(value.headers).map(name=>name.toLowerCase());
    testParameters.value.forEach(row=>{ if(row.location==="header" && configuredHeaders.includes(row.name.toLowerCase())) {row.disabled=true;row.checked=false;row.value="";} });
    testPreviewOpen.value=true;
  }
  catch(cause){if(selected.value?.id!==endpoint.id) return;error.value=String(cause);if(error.value.includes("请求基地址")) await openProjectSettings(activeSource.value);}
  finally{testPreviewLoading.value=false;}
}
async function sendEndpointTest() {
  if(!testPreview.value || testingEndpointId.value || selected.value?.id!==testPreview.value.endpointId) return;
  const preview=testPreview.value;
  let parameters;
  try {
    parameters=selectedTestValues();
    if(/\{[^}]+\}/.test(testRequestUrl.value)) throw new Error("请勾选并填写路径参数后再发送。");
  } catch(cause) { testPreviewError.value=String(cause);return; }
  testingEndpointId.value=testPreview.value.endpointId;error.value="";message.value="";testPreviewError.value="";
  try {
    const result=await executeApiEndpointTest({endpointId:testPreview.value.endpointId,url:testRequestUrl.value,body:null,parameters,confirmed:testPreviewConfirmed.value});
    if(testPreview.value!==preview || selected.value?.id!==preview.endpointId) return;
    testResult.value=result;
    testPreviewOpen.value=false;
    const summary=`收到响应：HTTP ${testResult.value.status}，耗时 ${testResult.value.elapsedMs} ms。`;
    if(testResponseWarning.value) error.value=`${summary}${testResponseWarning.value}`;
    else if(!testResult.value.success) error.value=summary;
    else message.value=summary;
  } catch(cause){if(testPreview.value===preview)testPreviewError.value=String(cause);}
  finally{testingEndpointId.value="";}
}
async function openTagExport(row:ApiTreeRow) {
  if(!activeSource.value || !row.tagPath) return;
  const source=activeSource.value.id;
  tagExportLoading.value=true;error.value="";
  try {
    const value=await getApiTagExport(activeSource.value.id,row.tagPath);
    if(source!==selectedSourceId.value) return;
    Object.assign(tagExport,{parts:1},value);tagExportPart.value=1;tagExportVersion.value="3.0";tagExportOpen.value=true;
  } catch(cause){error.value=String(cause);}finally{tagExportLoading.value=false;}
}
async function copyTagExportUrl() {
  if(!tagExportUrl.value) return;
  try { await navigator.clipboard.writeText(tagExportUrl.value);message.value=`“${tagExport.tagPath}”${(tagExport.parts||1)>1 ? "第 "+tagExportPart.value+" 卷" : "整个标签"}的 OpenAPI ${tagExportVersion.value} URL 已复制。`; }
  catch(cause){error.value=String(cause);}
}
function openTagExportUrl() {
  if(tagExportUrl.value) window.open(tagExportUrl.value,"_blank","noopener,noreferrer");
}
onMounted(() => { void load();document.addEventListener("pointerdown",closeProjectSwitch); });
onBeforeUnmount(() => { disposed=true; removeAfter(); removeError();  settingsVersion++; testConfig.token=""; navigationVersion++; document.removeEventListener("pointerdown",closeProjectSwitch); });
</script>

<template>
  <div class="view api-docs-view">
    <header class="page-header"><div><h1>接口文档中心</h1><p>统一管理和检索 Apifox OpenAPI 文档</p></div><div><RouterLink v-if="!credential.configured" class="button secondary link-button" to="/settings">配置 Apifox 令牌</RouterLink><button class="button secondary" :disabled="syncBusy || !sources.length || !credential.configured" @click="syncAll">{{ syncingAll ? "同步中…" : "同步全部" }}</button><button v-if="activeSource" class="button secondary" @click="openProjectSettings(activeSource)">项目设置</button><button class="button primary" @click="openProjectSettings(null)">＋ 新增 Apifox 项目</button></div></header>
    <OperationNotice :key="`${selectedSourceId}:${syncAttempt}`" v-model:error="error" v-model:message="message" :retry="retryNotice"
      :retry-label="retrySyncId ? '重试同步' : '重试读取'" :busy="loading || syncBusy" />
    <section v-if="!loading && !credential.configured" class="panel api-onboarding"><b>先配置 Apifox API 访问令牌</b><p>令牌只保存在 Windows 凭据库，接口文档缓存才会写入本地 SQLite。</p><RouterLink class="button primary link-button" to="/settings">前往设置</RouterLink></section>
    <div v-if="projectPath" class="api-binding">
      <span :title="projectPath">{{ projectPath }} · {{ linkedSource && linkedSource===selectedSourceId ? "已关联当前文档" : "请选择对应的接口项目" }}</span>
      <button v-if="activeSource && linkedSource!==activeSource.id" class="button secondary small" @click="bindProject">关联当前项目</button>
      <button class="icon-button" aria-label="关闭关联提示" @click="projectPath=''">×</button>
    </div>
    <section class="panel api-docs-layout">
      <main class="api-endpoint-panel">
        <header><div class="api-endpoint-heading"><div ref="projectSwitchRef" class="api-project-switch" @keydown.esc.stop="projectSwitchOpen=false"><button class="api-project-switch-trigger" type="button" aria-haspopup="listbox" :aria-expanded="projectSwitchOpen" @click="projectSwitchOpen=!projectSwitchOpen"><strong>{{ sourceName(activeSource) }}</strong><span class="api-project-switch-chevron" aria-hidden="true"></span></button><small v-if="activeSource">项目 ID：{{ activeSource.externalProjectId }} · 更新于 {{ formatTime(activeSource.lastSyncedAt) }}</small><div v-if="projectSwitchOpen" class="api-project-switch-menu panel" role="listbox" aria-label="Apifox 项目"><button v-for="item in sources" :key="item.id" type="button" role="option" :aria-selected="item.id===selectedSourceId" :class="{active:item.id===selectedSourceId}" @click="selectSourceById(item.id)"><span><b>{{ sourceName(item) }}</b><small>项目 ID：{{ item.externalProjectId }}</small></span><em>{{ item.endpointCount }} 个接口</em></button><p v-if="!sources.length">尚未添加 Apifox 项目</p></div></div></div><div v-if="activeSource" class="api-source-actions"><button class="button secondary small" :disabled="syncBusy || !credential.configured" @click="syncOne(activeSource)">{{ syncingSourceId===activeSource.id ? "同步中…" : "↻ 同步" }}</button></div></header>
        <div v-if="activeSource?.lastError" class="api-cache-warning"><b>{{ activeSource.syncStatus==='stale' ? '正在使用上次成功缓存' : '同步未完成' }}</b><span>{{ activeSource.lastError }}</span></div>
        <div class="api-filters">
          <label><svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="m15 15 6 6"/></svg>
            <input v-model="query" type="search" aria-label="搜索接口" placeholder="搜索名称、路径、描述、参数或字段" title="可用空格组合方法、中文名称、路径、Operation ID、参数、请求和响应字段">
          </label>
          <div class="api-options" role="group" aria-label="筛选接口">
            <select v-model="method" aria-label="请求方式">
              <option value="">全部方式</option>
              <option v-for="verb in ['GET','POST','PUT','DELETE','PATCH','HEAD','OPTIONS','TRACE']" :key="verb">{{ verb }}</option>
            </select>
            <select v-if="!crossSearch && moduleOptions.length>1" v-model="moduleFilter" aria-label="接口模块" :title="moduleTitle">
              <option value="">全部模块</option>
              <option v-for="[id,label] in moduleOptions" :key="id" :value="id">{{ label }}</option>
            </select>
            <select v-model="category" aria-label="接口筛选">
              <option value="">全部接口</option><option value="favorite">我的收藏</option>
              <option value="recent">最近查看</option><option value="updated">近七天更新</option>
              <option value="changed">仅看变更</option><option value="unread">未读更新</option>
            </select>
            <button type="button" class="button small api-cross-search" :aria-pressed="allSources"
              :title="allSources ? '输入关键词后搜索所有项目' : '当前仅搜索本项目'" @click="allSources=!allSources">
              跨项目搜索<span aria-hidden="true"></span>
            </button>
          </div>
          <div class="api-meta">
            <small role="status">{{ searching || loading || detailLoading ? "读取中…" : filtered.length+" 个接口" }}</small>
            <button v-if="activeSource" class="text-button" @click="historyFor()">同步详情与变更</button>
          </div>
          <small v-if="searchError" class="danger-text">{{ searchError }}</small>
          <small v-if="gapError" class="danger-text">{{ gapError }}</small>
        </div>
        <div class="api-endpoint-list" aria-label="接口目录树">
          <details v-if="incompleteResults.length" class="api-gap" :open="!!query.trim() || !filtered.length">
            <summary>详情待补全 · {{ incompleteResults.length }} 项</summary>
            <button v-for="item in incompleteResults.slice(0,limit)" :key="item.sourceId+'#'+item.id" type="button"
              class="text-button" @click="openIssue(item)">{{ item.label }} · #{{ item.id }}
              <small v-if="crossSearch">{{ sourceLabel(item.sourceId) }}</small>
            </button>
            <button v-if="incompleteResults.length>limit" class="text-button" @click="limit+=250">继续显示待补全记录</button>
          </details>
          <template v-for="row in treeRows.slice(0,limit)" :key="row.key">
            <div v-if="row.kind==='group'" class="api-tree-group" :style="{paddingLeft:`${12+row.depth*16}px`}"><button class="api-tree-toggle" :aria-expanded="row.expanded" @click="toggleTreeGroup(row)"><span class="disclosure-icon tree" aria-hidden="true"></span><b>{{ row.name }}</b><span v-if="row.tagPath && unreadFolderCounts.has(row.tagPath)" class="api-update-badge" :title="`${unreadFolderCounts.get(row.tagPath)} 个接口有更新，展开后清除提示`">有更新</span><em>{{ row.count }}</em></button><button v-if="activeSource && row.tagPath" class="api-resync" title="核查所在模块，更新此目录已有和新增的接口" :disabled="syncBusy || !credential.configured" @click="syncOne(activeSource,{tag:row.tagPath})">↻</button><button class="api-tag-export-trigger" title="导出整个标签的 OpenAPI URL" :disabled="tagExportLoading" @click="openTagExport(row)">URL</button></div>
            <button v-else class="api-tree-endpoint" :class="{active:row.item?.id===selected?.id}" :style="{paddingLeft:`${15+row.depth*16}px`}" @click="selectTreeEndpoint(row.item)"><span class="api-method" :class="row.item?.method.toLowerCase()">{{ row.item?.method }}</span><span class="api-tree-copy"><b :title="row.item?.title">{{ row.item?.favorite ? '★ ' : '' }}{{ row.item?.title }}</b><code :title="row.item?.path">{{ row.item?.path }}</code>
                <small v-if="crossSearch && row.item">{{ sourceLabel(row.item.sourceId) }}</small>
                <small v-if="row.item?.fieldMatch" :title="row.item.fieldMatch">{{ row.item.fieldMatch }}</small>
                <small v-if="row.item?.remoteId" :title="'原始接口编号 '+row.item.remoteId">#{{ row.item.remoteId }}</small></span><span v-if="endpointUpdate(row.item)" class="api-update-badge">{{ endpointUpdate(row.item)==='added' ? '新增' : '更新' }}</span><em v-if="row.item?.deprecated">弃用</em></button>
          </template>
          <button v-if="treeRows.length>limit" class="button secondary small" @click="limit+=250">继续显示（还剩 {{ treeRows.length-limit }} 行）</button>
          <p v-if="!activeSource && !loading && !error && !incompleteResults.length && !filtered.length">请选择或添加接口项目。</p>
          <p v-if="activeSource && !incompleteResults.length && !filtered.length && !loading && !detailLoading && !searching && !error && !searchError">{{ endpoints.length ? "没有符合筛选条件的接口。" : "尚无缓存，请点击同步。" }}</p>
        </div>
      </main>

      <article class="api-detail-panel">
        <div v-if="detailLoading" class="api-detail-loading" role="status"><i></i><b>正在加载接口详情</b><span>请求参数、请求体和响应定义加载完成后会显示在这里。</span></div>
        <template v-else-if="selected">
          <header><div><span class="api-method large" :class="selected.method.toLowerCase()">{{ selected.method }}</span><div><h2>{{ selected.title }}</h2><button class="api-path-copy" title="复制接口路径" @click="copyPath"><code>{{ selected.path }}</code><span>复制</span></button></div></div><div><button class="button secondary small" :disabled="testingEndpointId===selected.id || testPreviewLoading" @click="runEndpointTest">{{ testPreviewLoading ? "生成预览…" : testingEndpointId===selected.id ? "测试中…" : "接口测试" }}</button><button class="button secondary small" @click="copyRequestCode">复制接口代码</button><button class="button primary small" @click="copyMarkdown">复制 Markdown</button></div></header>
          <div class="api-detail-scroll">
            <div class="api-context">
              <button class="text-button" :aria-pressed="!!selected.favorite" @click="toggleFavorite(selected)">{{ selected.favorite ? '★ 已收藏' : '☆ 收藏' }}</button>
              <button class="text-button" @click="historyFor(selected.id)">变更记录</button>
              <button v-if="activeSource && selected.remoteId" class="text-button" :disabled="syncBusy || !credential.configured" @click="syncOne(activeSource,{ids:[selected.remoteId],module:selected.moduleId})">同步本接口</button>
              <button v-if="activeSource && selected.moduleId && selected.remoteId" class="text-button" :disabled="syncBusy || !credential.configured" @click="syncOne(activeSource,{module:selected.moduleId})">同步所在模块</button>
              <small v-if="selected.remoteId">接口 #{{ selected.remoteId }}</small>
            </div>
            <section class="api-summary"><p>{{ selected.description || "暂无接口说明。" }}</p><div><span v-for="item in selected.tags" :key="item">{{ item }}</span><span v-if="selected.operationId">{{ selected.operationId }}</span><span v-if="selected.deprecated" class="danger">已弃用</span></div></section>
            <section v-if="testResult" class="api-test-result" :class="{success:testResult.success && !testResponseWarning,error:!testResult.success || !!testResponseWarning}"><header><div><h3>接口测试结果</h3><p><b>HTTP {{ testResult.status }}</b> {{ testResult.statusText }} · {{ testResult.elapsedMs }} ms</p></div><span>{{ testResult.method }} {{ testResult.url }}</span></header><p v-if="testResponseWarning" role="alert">{{ testResponseWarning }}</p><div class="api-test-result-grid"><article><b>请求数据</b><pre>{{ pretty(testResult.requestData) }}</pre></article><article><b>实际响应数据</b><small v-if="testResult.contentType">{{ testResult.contentType }}</small><pre>{{ testResult.responseData===null ? '（空响应）' : pretty(testResult.responseData) }}</pre><p v-if="testResult.truncated">响应超过 1 MB，当前只展示前 1 MB。</p></article></div></section>
            <section><h3>请求参数</h3><div class="api-table-wrap"><table><thead><tr><th>名称</th><th>位置</th><th>类型</th><th>必填</th><th>说明</th><th>示例</th></tr></thead><tbody><tr v-for="(item,index) in parameters" :key="index"><td><code>{{ asText(item.name) }}</code></td><td>{{ asText(item.in) }}</td><td>{{ schemaType(asObject(item.schema)) }}</td><td>{{ asBoolean(item.required) ? '是' : '否' }}</td><td>{{ asText(item.description) || '—' }}</td><td><pre>{{ parameterExample(item) || '—' }}</pre></td></tr><tr v-if="!parameters.length"><td colspan="6">无请求参数</td></tr></tbody></table></div></section>
            <section><h3>请求体 <small v-if="asBoolean(requestBody.required)">必填</small></h3><article v-for="item in requestContent" :key="item.contentType" class="api-schema-card"><b>{{ item.contentType }}</b><div class="api-table-wrap"><table><thead><tr><th>字段</th><th>类型</th><th>必填</th><th>说明</th><th>示例</th></tr></thead><tbody><tr v-for="(row,position) in schemaRows(item.body.schema)" :key="position+row.name"><td><code>{{ row.name }}</code></td><td>{{ row.type }}</td><td>{{ row.required ? '是':'否' }}</td><td>{{ row.description || '—' }}</td><td><pre>{{ row.example || '—' }}</pre></td></tr><tr v-if="!schemaRows(item.body.schema).length"><td colspan="5">未声明字段结构</td></tr></tbody></table></div><details v-if="item.body.example"><summary>请求示例</summary><pre>{{ pretty(item.body.example) }}</pre></details></article><p v-if="!requestContent.length">无请求体。</p></section>
            <section><h3>响应</h3><article v-for="item in responses" :key="item.status" class="api-response-card"><header><b>{{ item.status }}</b><span>{{ asText(item.response.description) || '未填写说明' }}</span></header><div v-for="content in responseContents(item.response)" :key="content.contentType" class="api-schema-card"><b>{{ content.contentType }}</b><div class="api-table-wrap"><table><thead><tr><th>字段</th><th>类型</th><th>必填</th><th>说明</th><th>示例</th></tr></thead><tbody><tr v-for="(row,position) in schemaRows(content.body.schema)" :key="position+row.name"><td><code>{{ row.name }}</code></td><td>{{ row.type }}</td><td>{{ row.required ? '是':'否' }}</td><td>{{ row.description || '—' }}</td><td><pre>{{ row.example || '—' }}</pre></td></tr><tr v-if="!schemaRows(content.body.schema).length"><td colspan="5">未声明字段结构</td></tr></tbody></table></div><details v-if="content.body.example || content.body.examples"><summary>响应示例</summary><pre>{{ pretty(content.body.example || content.body.examples) }}</pre></details></div></article><p v-if="!responses.length">暂无响应定义。</p></section>
            <section><h3>鉴权</h3><p>{{ securityNames.length ? securityNames.join('、') : '未声明鉴权方案。' }}</p></section>
            <section v-if="warnings.length" class="api-warnings"><h3>解析提示</h3><p v-for="item in warnings" :key="item">{{ item }}</p></section>
          </div>
        </template>
        <div v-else class="api-detail-empty"><b>选择项目和接口查看详情</b></div>
      </article>
    </section>

    <ApiSyncPanel v-if="historyOpen && activeSource" :source="activeSource" :endpoint-id="historyEndpoint" :focus-issue="historyIssue" :revision="revision" :busy="syncBusy" :configured="credential.configured" @sync="activeSource && syncOne(activeSource,$event)" @close="historyOpen=false" @open="openChange" />
    <div v-if="configOpen" class="editor-backdrop" @click.self="!savingSettings && (configOpen=false)"><aside class="task-editor api-project-settings-editor"><header><div><h2>{{ config.id ? '项目设置' : '新增 Apifox 项目' }}</h2></div><button class="icon-button" @click="!savingSettings && (configOpen=false)">×</button></header><div class="api-project-settings-scroll"><p v-if="settingsReadError" role="alert" class="danger-text">无法读取原设置，已暂停保存。{{ settingsReadError }} <button class="text-button" @click="openProjectSettings(sources.find(item=>item.id===config.id))">重新读取</button></p><p v-if="error" class="danger-text">{{ error }}</p><section><h3>Apifox 项目</h3><div class="api-credential-status"><span>API 令牌：{{ credential.configured ? credential.source : '未配置' }}</span><RouterLink class="text-button" to="/settings">前往全局设置</RouterLink></div><label>Apifox 项目名称<input v-model="config.apifoxProjectName" autocomplete="off" placeholder="例如 client 接口项目"></label><label>Apifox 项目 ID<input v-model="config.externalProjectId" :readonly="!!config.id" :title="config.id ? '更换编号请新增项目，以免混用凭据和缓存' : ''" autocomplete="off" placeholder="在 Apifox 项目设置 → 基本设置中复制"></label><button v-if="config.id" type="button" class="text-button" :disabled="settingsLoading" @click="openProjectSettings(null)">改用其他项目编号，单独添加并保留原项目</button></section><section><h3>接口测试</h3><label>请求基地址<input v-model="testConfig.baseUrl" autocomplete="off" placeholder="例如 https://api.example.com；留空使用 OpenAPI servers[0]"></label><label>Token 请求头名称<input v-model="testConfig.tokenHeader" autocomplete="off" placeholder="例如 Authorization 或 hlzt-token"></label><label>Token 值<input v-model="testConfig.token" type="password" autocomplete="new-password" :placeholder="testTokenConfigured ? '已保存；留空不会覆盖' : '例如 Bearer xxx 或原始 Token'"></label><p>Token {{ testTokenConfigured ? '已保存到 Windows 凭据库' : '尚未配置' }}，不会写入数据库、日志或请求预览。</p><button v-if="testTokenConfigured" class="text-button danger-text api-clear-token" :disabled="settingsLoading" @click="clearTestToken">清除当前项目 Token</button></section><section title="GET、DELETE 使用 params；POST、PUT、PATCH 使用 data；路径参数自动加入函数参数。"><h3>复制代码模板</h3><label>请求客户端<select v-model="codeTemplate.client"><option value="request">request 封装</option><option value="axios">axios</option><option value="uni-request">uni.request</option></select></label><label>函数名前缀<input v-model="codeTemplate.functionPrefix" autocomplete="off" placeholder="例如 _ 或 api"></label><label class="api-template-check"><input v-model="codeTemplate.typescript" type="checkbox"><span>生成 TypeScript 参数类型</span></label><label v-if="codeTemplate.client!=='uni-request'" class="api-template-check"><input v-model="codeTemplate.includeImport" type="checkbox"><span>在代码顶部包含 import</span></label><label v-if="codeTemplate.includeImport && codeTemplate.client!=='uni-request'">导入路径<input v-model="codeTemplate.importPath" autocomplete="off" :placeholder="codeTemplate.client==='axios' ? 'axios' : '@/utils/request'"></label></section></div><footer><button v-if="activeSource && config.id===activeSource.id" class="text-button danger-text" :disabled="settingsLoading" @click="removeSource(activeSource)">删除当前项目</button><span v-else></span><button class="button secondary" @click="!savingSettings && (configOpen=false)">取消</button><button class="button primary" :disabled="settingsLoading || !!settingsReadError || !config.externalProjectId.trim() || !config.apifoxProjectName.trim() || !testConfig.tokenHeader.trim()" @click="persistProjectSettings">{{ settingsLoading ? (savingSettings ? '保存中…' : '读取中…') : config.id ? '保存项目设置' : '新增项目' }}</button></footer></aside></div>
    <div v-if="testPreviewOpen && testPreview" class="editor-backdrop" @click.self="testPreviewOpen=false"><aside class="task-editor api-test-preview-editor"><header><div><h2>确认接口测试请求</h2></div><button class="icon-button" @click="testPreviewOpen=false">×</button></header><div class="api-test-preview-scroll"><div class="api-preview-warning" :class="{danger:testPreview.requiresConfirmation}"><b>{{ testPreview.requiresConfirmation ? '可能修改真实数据' : '发送前确认' }}</b><span>{{ testPreview.warning }}</span></div><div v-if="testPreviewError" class="api-preview-error">{{ testPreviewError }}</div><label>最终请求地址<input :value="testRequestUrl" readonly title="根据勾选参数自动生成；基地址在项目设置中修改"></label><section><b>请求头</b><div class="api-preview-headers"><span v-for="(value,name) in testPreview.headers" :key="name"><code>{{ name }}</code><em>{{ value }}</em></span><small v-if="!Object.keys(testPreview.headers).length">没有额外请求头</small></div></section><details class="api-test-parameters" open><summary>请求参数（已选 {{ testParameters.filter(row=>row.checked).length }} / {{ selectableParameters.length }}）</summary><p>必填参数默认勾选且不可取消，已生成初始值；分页参数默认填入。可选参数勾选后允许为空，仅校验必填参数。对象和数组可填写 JSON。</p><label class="api-parameter-select-all"><input type="checkbox" :checked="allTestParametersSelected" :indeterminate="!allTestParametersSelected && testParameters.some(row=>row.checked)" :disabled="!selectableParameters.length" @change="selectAllTestParameters">全选</label><div class="api-parameter-list"><div v-for="row in testParameters" :key="row.location+':'+row.name" class="api-parameter-row"><input v-model="row.checked" type="checkbox" :disabled="row.disabled || row.required" :aria-label="'选择 '+row.location+'.'+row.name"><div><b>{{ row.name }}</b><small>{{ row.location }} · {{ row.type }}{{ row.required ? ' · 必填' : '' }}</small><small v-if="row.description">{{ row.description }}</small><small v-if="row.disabled">凭据或只读字段，不在此处传入</small><textarea v-if="row.type==='object' || row.type==='array'" v-model="row.value" :disabled="!row.checked" :aria-label="'参数值 '+row.location+'.'+row.name" placeholder="填写 JSON" rows="3" spellcheck="false"></textarea><input v-else v-model="row.value" :disabled="!row.checked" :aria-label="'参数值 '+row.location+'.'+row.name" :placeholder="row.type==='boolean' ? 'true / false' : '勾选后填写参数值'" autocomplete="off"></div></div><p v-if="!testParameters.length">文档未声明可选参数。</p></div></details><label v-if="testPreview.requiresConfirmation" class="api-danger-confirm"><input v-model="testPreviewConfirmed" type="checkbox"><span>我已核对地址和请求体，并确认该请求可能修改真实业务数据</span></label></div><footer><span></span><button class="button secondary" @click="testPreviewOpen=false">取消</button><button class="button primary" :disabled="testingEndpointId===testPreview.endpointId || !testPreviewUrl.trim() || (testPreview.requiresConfirmation && !testPreviewConfirmed)" @click="sendEndpointTest">{{ testingEndpointId===testPreview.endpointId ? '发送中…' : `发送 ${testPreview.method} 请求` }}</button></footer></aside></div>
    <div v-if="tagExportOpen" class="editor-backdrop" @click.self="tagExportOpen=false"><aside class="task-editor api-tag-export-editor"><header><div><h2>标签 OpenAPI 导出</h2><p>“{{ tagExport.tagPath }}”及其子标签，共 {{ tagExport.endpointCount }} 个接口</p></div><button class="icon-button" @click="tagExportOpen=false">×</button></header><label>OpenAPI 版本<select v-model="tagExportVersion"><option value="3.0">OpenAPI 3.0</option><option value="3.1">OpenAPI 3.1</option></select></label><label v-if="(tagExport.parts||1)>1">同方法同路径已分卷，请逐卷导出<select v-model.number="tagExportPart"><option v-for="n in tagExport.parts" :key="n" :value="n">第 {{ n }} 卷 / 共 {{ tagExport.parts }} 卷</option></select></label><label>工作台本地 URL<input :value="tagExportUrl" readonly></label><p>本地只读 URL，退出工作台后不可访问；敏感示例已脱敏</p><footer><span></span><button class="button secondary" @click="openTagExportUrl">打开 URL</button><button class="button primary" @click="copyTagExportUrl">复制 URL</button></footer></aside></div>
  </div>
</template>

<style scoped>
.api-binding,.api-context{display:flex;align-items:center;gap:8px;flex-wrap:wrap}
.api-filters label:focus-within{border-color:var(--primary)}
.api-options{container-type:inline-size;display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:7px 8px;margin-top:8px}
.api-options select,.api-options .api-cross-search{
  width:100%;min-width:0;height:var(--control-height-small);padding:0 9px;
  border:1px solid var(--line);border-radius:var(--control-radius);
  background:var(--surface-2);color:var(--text);font-size:12px;font-weight:400;
}
.api-options select{overflow:hidden;text-overflow:ellipsis;white-space:nowrap;cursor:pointer}
.api-options .api-cross-search{justify-content:space-between;gap:4px}
.api-cross-search:nth-child(3){grid-column:1/-1}
.api-cross-search span{display:flex;align-items:center;flex:none;width:24px;height:14px;padding:2px;border-radius:9px;background:var(--muted)}
.api-cross-search span::before{content:"";width:10px;height:10px;border-radius:50%;background:var(--surface)}
.api-cross-search[aria-pressed=true] span{justify-content:flex-end;background:var(--primary)}
.api-options .api-cross-search[aria-pressed=true]{border-color:var(--primary);background:color-mix(in srgb,var(--primary) 10%,var(--surface))}
.api-options :is(select,button):hover{border-color:var(--primary)}
.api-options :is(select,button):focus-visible{outline:2px solid var(--primary);outline-offset:1px}
@container (max-width:260px){
  .api-options select,.api-options .api-cross-search{padding-inline:5px}
  .api-options .api-cross-search{gap:3px}
  .api-cross-search span{width:20px}
}
.api-meta{display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:6px}
.api-meta small{font-variant-numeric:tabular-nums}
.api-meta .text-button,.api-context .text-button{font-size:12px;white-space:nowrap}
.api-context{gap:14px;padding-bottom:12px}
.api-binding span{min-width:0;flex:1;overflow:hidden;white-space:nowrap;text-overflow:ellipsis;font-size:13px}
.api-meta small,.api-context small,.api-tree-copy small{color:var(--muted);font-size:11px}
.api-tree-copy small{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.api-resync{font:inherit;flex:0 0 auto;padding:3px 4px;background:transparent;color:var(--muted);border:0}
.api-resync:hover{color:var(--primary)}
.api-detail-panel>header>div{flex-wrap:wrap;max-width:100%;min-width:0;overflow-wrap:anywhere}
.api-detail-panel>header>div>div{max-width:100%;min-width:0}
.api-detail-panel>header .api-path-copy{max-width:100%;overflow-wrap:anywhere}
.api-gap{padding:8px 12px;font-size:12px;color:var(--warning);border-bottom:1px solid var(--line)}
.api-gap summary{cursor:pointer}
.api-gap .text-button{display:block;width:100%;margin-top:8px;white-space:normal;text-align:left;overflow-wrap:anywhere}
.api-gap small{display:block;color:var(--muted)}
.api-docs-layout .api-endpoint-list .api-tree-endpoint{height:auto;min-height:52px}
.api-docs-layout .api-endpoint-list .api-tree-group{gap:3px}

.api-update-badge{flex:0 0 auto;white-space:nowrap;padding:2px 5px;border-radius:4px;font-size:11px;line-height:1.5;color:var(--primary);background:color-mix(in srgb,var(--primary) 14%,var(--surface))}
.api-test-parameters{min-width:0}
.api-test-parameters p{color:var(--muted);font-size:13px}
.api-parameter-select-all{display:flex!important;align-items:center;gap:8px;margin:12px 0}
.api-parameter-list{max-height:420px;overflow:auto;display:grid;gap:10px}
.api-parameter-row{display:grid;grid-template-columns:20px minmax(0,1fr);gap:10px;padding:12px;border:1px solid var(--line);border-radius:8px}
.api-parameter-row>div{display:grid;gap:6px;min-width:0}
.api-parameter-row small{color:var(--muted);overflow-wrap:anywhere}
.api-parameter-row input[type=checkbox],.api-parameter-select-all input[type=checkbox]{width:16px!important;height:16px;min-height:0;margin:3px 0;accent-color:var(--primary)}
.api-parameter-row input:disabled,.api-parameter-row textarea:disabled{opacity:.5}
.api-docs-view{height:calc(100vh - 118px);min-height:600px;display:flex;flex-direction:column;overflow:hidden}.api-docs-view>.page-header{flex:0 0 72px}
.api-onboarding{margin-bottom:12px;padding:18px;display:flex;align-items:center;gap:14px}.api-onboarding p{flex:1;margin:0;color:var(--muted)}
.api-docs-layout{flex:1;min-height:0;display:grid;grid-template-columns:300px minmax(0,1fr);overflow:hidden}.api-endpoint-panel,.api-detail-panel{min-width:0;min-height:0;display:flex;flex-direction:column}.api-endpoint-panel{border-right:1px solid var(--line)}.api-endpoint-panel>header{min-height:67px;padding:11px 14px;border-bottom:1px solid var(--line);display:flex;align-items:center;justify-content:space-between;gap:10px;overflow:visible}.api-endpoint-heading{min-width:0;display:flex!important;align-items:center;gap:9px!important}.api-project-switch{position:relative;min-width:0;display:grid;gap:5px}.api-project-switch-trigger{min-width:0;max-width:220px;display:flex;align-items:center;gap:8px;border:0;border-radius:6px;background:transparent;color:var(--text);padding:3px 5px;text-align:left}.api-project-switch-trigger:hover,.api-project-switch-trigger:focus-visible,.api-project-switch-trigger[aria-expanded="true"]{background:var(--primary-soft);color:var(--primary);outline:0}.api-project-switch-trigger strong{min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:18px;line-height:1.2}.api-project-switch-chevron{width:7px;height:7px;flex:0 0 auto;border-right:2px solid currentColor;border-bottom:2px solid currentColor;transform:rotate(45deg) translateY(-2px);transition:transform .15s ease}.api-project-switch-trigger[aria-expanded="true"] .api-project-switch-chevron{transform:rotate(225deg) translate(-1px,-1px)}.api-project-switch>small{color:var(--muted);font-size:10px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}.api-project-switch-menu{position:absolute;z-index:80;top:calc(100% + 7px);left:0;width:min(280px,calc(100vw - 48px));max-height:310px;padding:6px;overflow-y:auto;box-shadow:0 16px 40px rgba(0,0,0,.36)}.api-project-switch-menu>button{width:100%;display:flex;align-items:center;justify-content:space-between;gap:10px;border:0;border-radius:7px;background:transparent;color:var(--text);padding:10px;text-align:left}.api-project-switch-menu>button:hover,.api-project-switch-menu>button:focus-visible,.api-project-switch-menu>button.active{background:var(--primary-soft);color:var(--primary);outline:0}.api-project-switch-menu>button>span{min-width:0;display:grid;gap:4px}.api-project-switch-menu b,.api-project-switch-menu small{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.api-project-switch-menu small{color:var(--muted);font-size:9px}.api-project-switch-menu em{flex:0 0 auto;color:var(--muted);font-size:9px;font-style:normal}.api-project-switch-menu>p{margin:0;padding:16px 10px;color:var(--muted)}.api-endpoint-list{min-height:0;overflow-y:auto;overflow-x:hidden;flex:1;scrollbar-gutter:stable}.api-endpoint-list>p{padding:24px 14px;color:var(--muted);line-height:1.7}
.api-cache-warning{margin:10px 12px 0;padding:9px;border-radius:7px;background:color-mix(in srgb,var(--warning) 10%,var(--surface));color:var(--warning);display:grid;gap:4px;font-size:10px}.api-filters{padding:10px 12px;border-bottom:1px solid var(--line)}.api-filters label{height:37px;border:1px solid var(--line);border-radius:7px;display:flex;align-items:center;gap:7px;padding:0 9px;color:var(--muted)}.api-filters input{flex:1;min-width:0;border:0;outline:0;background:transparent;color:var(--text)}.api-tree-group,.api-tree-endpoint{width:100%;border:0;border-bottom:1px solid var(--line);background:transparent;color:inherit;text-align:left}.api-tree-group{min-height:43px;display:flex;align-items:center;gap:7px;padding-top:8px;padding-right:12px;padding-bottom:8px}.api-tree-group:hover{background:color-mix(in srgb,var(--primary) 6%,transparent)}.api-tree-chevron{width:12px;color:var(--muted);font-size:15px;text-align:center}.api-tree-group b{min-width:0;flex:1;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;font-size:13px}.api-tree-group em{color:var(--muted);font-size:11px;font-style:normal}.api-tree-endpoint{min-height:62px;display:flex;align-items:flex-start;gap:9px;padding-top:9px;padding-right:12px;padding-bottom:9px}.api-tree-endpoint:hover,.api-tree-endpoint.active{background:var(--primary-soft)}.api-tree-copy{min-width:0;flex:1;display:grid;gap:5px}.api-tree-copy b,.api-tree-copy code{overflow:hidden;text-overflow:ellipsis;white-space:nowrap}.api-tree-copy b{font-size:12px}.api-tree-copy code{color:var(--muted);font-size:11px}.api-tree-endpoint>em{font-size:9px;color:var(--danger);font-style:normal}
/* 方法名称保留 GET/POST 等文字语义，颜色随主题提供可读对比。 */
.api-method{min-width:47px;padding:4px 5px;border-radius:5px;background:var(--surface-2);color:var(--muted);font-size:8px;font-weight:800;text-align:center}.api-method.get{background:color-mix(in srgb,var(--success) 13%,var(--surface));color:var(--success)}.api-method.post{background:color-mix(in srgb,var(--primary) 8%,var(--surface));color:var(--primary)}.api-method.put,.api-method.patch{background:color-mix(in srgb,var(--warning) 14%,var(--surface));color:var(--warning)}.api-method.delete{background:color-mix(in srgb,var(--danger) 13%,var(--surface));color:var(--danger)}.api-method.large{font-size:10px;padding:7px;min-width:56px}
.api-detail-panel>header{min-height:82px;padding:12px 16px;border-bottom:1px solid var(--line);display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap}.api-detail-panel>header>div{display:flex;align-items:center;gap:10px}.api-detail-panel h2{margin:0 0 6px;font-size:19px}.api-detail-panel header code{color:var(--muted);font-size:13px}.api-detail-scroll{flex:1;min-height:0;overflow-y:auto;overflow-x:hidden;padding:18px;font-size:13px;line-height:1.65;scrollbar-gutter:stable}.api-detail-scroll>section{margin-bottom:24px}.api-detail-scroll h3{font-size:15px;margin:0 0 11px}.api-detail-scroll h3 small{color:var(--danger);font-size:11px}.api-summary p{font-size:14px;line-height:1.75}.api-summary div{display:flex;gap:7px;flex-wrap:wrap}.api-summary span{padding:5px 8px;border-radius:5px;background:var(--surface-2);font-size:11px;color:var(--muted)}.api-summary span.danger{color:var(--danger)}.api-table-wrap{max-width:100%;overflow:auto;border:1px solid var(--line);border-radius:7px}.api-table-wrap table{width:100%;border-collapse:collapse;font-size:12px}.api-table-wrap th,.api-table-wrap td{padding:9px 10px;border-bottom:1px solid var(--line);text-align:left;vertical-align:top;line-height:1.55}.api-table-wrap th{position:sticky;top:0;background:var(--surface-2);color:var(--muted);white-space:nowrap}.api-table-wrap code{font-size:12px}.api-table-wrap pre{margin:0;max-width:260px;white-space:pre-wrap;word-break:break-all;font:inherit}.api-schema-card{display:grid;gap:9px;margin:10px 0}.api-schema-card details{border:1px solid var(--line);border-radius:7px;padding:10px}.api-schema-card details pre{max-height:360px;overflow:auto;white-space:pre-wrap;word-break:break-word;font-size:12px;line-height:1.65}.api-response-card{border:1px solid var(--line);border-radius:8px;margin:10px 0;padding:12px}.api-response-card>header{display:flex;gap:10px;margin-bottom:9px}.api-response-card>header b{color:var(--primary)}.api-response-card>header span{color:var(--muted)}.api-warnings{padding:12px;border-radius:8px;background:color-mix(in srgb,var(--warning) 10%,var(--surface))}.api-warnings p{color:var(--warning)}.api-detail-empty{margin:auto;text-align:center;color:var(--muted)}.api-detail-empty b{color:var(--text);font-size:16px}.api-source-editor>p{padding:0 18px;color:var(--muted)}
.api-detail-empty{padding:20px}
.api-source-actions{display:flex!important;align-items:center;gap:6px}
.api-tree-toggle{min-width:0;flex:1;display:flex;align-items:center;gap:7px;border:0;background:transparent;color:inherit;text-align:left;padding:0}.api-tree-toggle b{min-width:0;flex:1}.api-tag-export-trigger{flex:0 0 auto;border:1px solid var(--line);border-radius:5px;background:var(--surface-2);color:var(--muted);font-size:9px;padding:4px 6px}.api-tag-export-trigger:hover{border-color:var(--primary);color:var(--primary)}
.api-path-copy{display:flex;align-items:center;gap:7px;border:0;background:transparent;padding:0;color:var(--muted);cursor:pointer}.api-path-copy:hover code,.api-path-copy:hover span{color:var(--primary)}.api-path-copy span{font-size:10px}
.api-detail-loading{margin:auto;display:grid;justify-items:center;gap:10px;padding:28px;text-align:center;color:var(--muted)}.api-detail-loading i{width:34px;height:34px;border:3px solid var(--line);border-top-color:var(--primary);border-radius:50%;animation:api-detail-spin .8s linear infinite}.api-detail-loading b{color:var(--text);font-size:15px}.api-detail-loading span{font-size:12px}@keyframes api-detail-spin{to{transform:rotate(360deg)}}
.api-test-result{border:1px solid var(--line);border-radius:9px;padding:14px;background:var(--surface-2)}.api-test-result.success{border-color:color-mix(in srgb,var(--success) 45%,var(--line))}.api-test-result.error{border-color:color-mix(in srgb,var(--danger) 45%,var(--line))}.api-test-result>header{display:flex;justify-content:space-between;gap:12px;align-items:flex-start;margin-bottom:12px}.api-test-result>header h3,.api-test-result>header p{margin:0}.api-test-result>header span{max-width:55%;color:var(--muted);font-size:11px;word-break:break-all}.api-test-result-grid{display:grid;grid-template-columns:minmax(0,.8fr) minmax(0,1.2fr);gap:10px}.api-test-result-grid article{min-width:0;border:1px solid var(--line);border-radius:7px;padding:10px;background:var(--surface)}.api-test-result-grid article>b{display:block;margin-bottom:7px}.api-test-result-grid small{display:block;color:var(--muted);margin-bottom:7px}.api-test-result-grid pre{max-height:300px;overflow:auto;margin:0;padding:10px;border-radius:6px;background:var(--surface-2);white-space:pre-wrap;word-break:break-word;font-size:12px;line-height:1.6}.api-test-result-grid p{color:var(--warning);font-size:11px}
.api-tag-export-editor>p{padding:0 18px;color:var(--muted);line-height:1.6}.api-project-settings-editor{width:min(760px,calc(100vw - 40px));height:100%;max-height:none;overflow:hidden;padding:0}.api-project-settings-editor>header{flex:0 0 auto;margin:0;padding:18px;border-bottom:1px solid var(--line)}.api-project-settings-editor>footer{flex:0 0 auto;margin:0;padding:14px 18px;border-top:1px solid var(--line);background:var(--surface)}.api-project-settings-scroll{flex:1;min-height:0;overflow-y:auto;padding:16px 18px;display:grid;align-content:start;gap:16px}.api-project-settings-scroll>section{display:grid;gap:12px;padding:15px;border:1px solid var(--line);border-radius:9px;background:var(--surface-2)}.api-project-settings-scroll h3{margin:0;font-size:15px}.api-project-settings-scroll section>label{padding:0}.api-project-settings-scroll section>p{margin:0;color:var(--muted);font-size:11px;line-height:1.6}.api-credential-status{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:9px 11px;border-radius:7px;background:var(--surface);color:var(--muted);font-size:12px}.api-clear-token{justify-self:start}
.api-test-preview-editor{width:min(720px,calc(100vw - 40px));max-height:calc(100vh - 56px);overflow:hidden}.api-test-preview-scroll{min-height:0;overflow-y:auto;padding:16px 18px;display:grid;gap:15px}.api-test-preview-scroll>label{padding:0}.api-test-preview-scroll textarea{width:100%;min-height:170px;resize:vertical;border:1px solid var(--line);border-radius:7px;background:var(--surface-2);color:var(--text);padding:10px;font:12px/1.6 Consolas,monospace}.api-preview-warning{display:grid;gap:5px;padding:11px;border:1px solid color-mix(in srgb,var(--warning) 45%,var(--line));border-radius:8px;background:color-mix(in srgb,var(--warning) 8%,var(--surface));color:var(--warning)}.api-preview-warning.danger{border-color:color-mix(in srgb,var(--danger) 45%,var(--line));background:color-mix(in srgb,var(--danger) 8%,var(--surface));color:var(--danger)}.api-preview-warning span{font-size:12px;line-height:1.6}.api-test-preview-scroll section{display:grid;gap:8px}.api-preview-headers{display:grid;border:1px solid var(--line);border-radius:7px;overflow:hidden}.api-preview-headers span{display:grid;grid-template-columns:minmax(130px,.5fr) minmax(0,1fr);gap:10px;padding:8px 10px;border-bottom:1px solid var(--line);font-size:12px}.api-preview-headers span:last-child{border-bottom:0}.api-preview-headers em{font-style:normal;color:var(--muted);word-break:break-all}.api-preview-headers small{padding:10px;color:var(--muted)}.api-test-preview-scroll details{border:1px solid var(--line);border-radius:7px;padding:10px}.api-test-preview-scroll details pre{max-height:220px;overflow:auto;white-space:pre-wrap;word-break:break-word;font-size:12px}.api-danger-confirm,.api-template-check{display:flex!important;align-items:flex-start!important;grid-template-columns:none!important;gap:9px!important}.api-danger-confirm{padding:11px!important;border:1px solid color-mix(in srgb,var(--danger) 40%,var(--line));border-radius:7px;color:var(--danger)!important}.api-danger-confirm input,.api-template-check input{width:auto!important;flex:0 0 auto;margin-top:2px}.api-code-template-editor{width:min(560px,calc(100vw - 40px))}.api-tag-export-editor input[readonly]{font-family:Consolas,monospace;color:var(--primary)}
.api-preview-error{padding:9px 11px;border-radius:7px;background:color-mix(in srgb,var(--danger) 10%,var(--surface));color:var(--danger);font-size:12px}
@media(max-width:1500px){.api-docs-layout{grid-template-columns:270px minmax(0,1fr)}}
</style>
