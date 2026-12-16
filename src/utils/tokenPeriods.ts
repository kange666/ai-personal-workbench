import type { TokenSummary, TokenTrendPoint, WorkSummary } from "../services/backend";

// 以总量为上限，避免已经计入输出的推理用量再次进入估算。
export function tokenCost(usage: Pick<TokenSummary, "totalTokens" | "inputTokens" | "cachedInputTokens" | "outputTokens" | "reasoningOutputTokens">, input:number, cached:number, output:number) {
  const cachedCount=Math.min(usage.inputTokens,usage.cachedInputTokens);
  const outputCount=Math.min(usage.outputTokens+usage.reasoningOutputTokens,Math.max(0,usage.totalTokens-usage.inputTokens));
  return ((usage.inputTokens-cachedCount)*input+cachedCount*cached+outputCount*output)/1_000_000;
}

export function highSessionRatio(usage: Pick<TokenSummary, "totalTokens" | "conversationCount" | "missingUsage">, top:number) {
  const count=usage.conversationCount-(usage.missingUsage||0);
  if(count<4 || !usage.totalTokens) return 0;
  const ratio=top*count/usage.totalTokens;
  return ratio>=3 ? ratio : 0;
}

function localKey(date:Date) {
  return [date.getFullYear(),String(date.getMonth()+1).padStart(2,"0"),String(date.getDate()).padStart(2,"0")].join("-");
}

export function tokenPeriods(points:TokenTrendPoint[], work?:WorkSummary, today=new Date()) {
  // 在本地中午做日期运算，跨时区与夏令时时仍按日历日比较。
  const y=today.getFullYear(), m=today.getMonth(), d=today.getDate();
  const day=(offset:number)=>localKey(new Date(y,m,d+offset,12));
  const thisMonday=-((today.getDay()+6)%7);
  const lastDay=new Date(y,m,0,12).getDate();
  const sum=(start:string,end:string)=>points.reduce((n,item)=>n+(item.date>=start && item.date<=end ? item.totalTokens : 0),0);
  const period=(name:string,start:string,previousStart:string,previousEnd:string)=>{
    const current=sum(start,day(0)), previous=sum(previousStart,previousEnd);
    const ratio=previous ? (current-previous)/previous*100 : null;
    const minutes=work?.daily.reduce((n,item)=>n+(item.date>=start && item.date<=day(0) ? item.minutes : 0),0);
    return { name,start,current,previous,previousStart,previousEnd,ratio,minutes };
  };
  const periods=[
    period("今天",day(0),day(-1),day(-1)),
    period("本周",day(thisMonday),day(thisMonday-7),day(-7)),
    period("本月",day(1-d),localKey(new Date(y,m-1,1,12)),localKey(new Date(y,m-1,Math.min(lastDay,d),12))),
  ];
  const active=points.filter(item=>item.date>=day(-7) && item.date<day(0) && item.totalTokens>0);
  const average=active.reduce((n,item)=>n+item.totalTokens,0)/Math.max(1,active.length);
  const highUsage=active.length>=3 && periods[0].current>2*average;
  return {periods,highUsage,average};
}
