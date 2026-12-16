export const dashboardLabels={
  overview:"今日概况与专注",
  priorities:"今天优先处理",
  alerts:"异常提醒（有异常时显示）",
  metrics:"工时、活动与 Token",
  activity:"自动记录与生活状态",
  projects:"本周项目投入",
  chart:"Codex 活跃趋势",
  recent:"最近报告",
  tests:"最近测试",
  history:"今日与本周成果",
};
export type DashboardKey=keyof typeof dashboardLabels;
export type DashboardBlock={key:DashboardKey;visible:boolean};
const storeKey="astrion.dashboard.v1";
const keys=Object.keys(dashboardLabels) as DashboardKey[];
export function defaultDashboard():DashboardBlock[] {
  return keys.map(key=>({key,visible:true}));
}
export function loadDashboard():DashboardBlock[]{
  try {
    const raw:unknown=JSON.parse(localStorage.getItem(storeKey)||"null");
    if(!Array.isArray(raw)) return defaultDashboard();
    const result:DashboardBlock[]=[];
    for(const entry of raw){
      if(!entry || !keys.includes(entry.key) || result.some(item=>item.key===entry.key)) continue;
      result.push({key:entry.key,visible:entry.visible!==false});
    }
    return [...result,...defaultDashboard().filter(item=>!result.some(value=>value.key===item.key))];
  }catch{return defaultDashboard();}
}
export function saveDashboard(layout:DashboardBlock[]){
  localStorage.setItem(storeKey,JSON.stringify(layout));
}

export function layoutRows(layout:DashboardBlock[],hasAlerts:boolean){
  const visible=layout.filter(item=>item.visible && (item.key!=="alerts" || hasAlerts));
  const wide=(item?:DashboardBlock)=>!item || ["overview","priorities","metrics","alerts","history"].includes(item.key);
  let left=true;
  return visible.map((item,i)=>{
    const full=wide(item) || (left && wide(visible[i+1]));
    left=full || !left;
    return {key:item.key,full};
  });
}
