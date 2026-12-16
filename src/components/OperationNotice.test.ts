import { flushPromises,mount } from "@vue/test-utils";
import { it,expect,vi,afterEach } from "vitest";
import OperationNotice from "./OperationNotice.vue";
import { publicError } from "../utils/feedback";
afterEach(()=>vi.useRealTimers());

it("自动收起成功信息，失败原因保留到关闭，普通刷新不能抹去",async()=>{
  vi.useFakeTimers();
  const wrapper=mount(OperationNotice,{props:{error:"读取失败",message:"其他操作成功"}});
  await wrapper.setProps({error:""});
  await vi.advanceTimersByTimeAsync(9000);
  expect(wrapper.emitted("update:message")).toEqual([[""]]);
  expect(wrapper.text()).toContain("读取失败");
  await wrapper.findAll("button").at(-1)!.trigger("click");
  expect(wrapper.text()).not.toContain("读取失败");
  wrapper.unmount();
});

it("只重试指定的读取动作，错误显示和复制前统一脱敏",async()=>{
  const retry=vi.fn().mockRejectedValue(new Error("第二次读取失败"));
  const error="https://anonymous:example@example.invalid/path?token=sensitive\nAuthorization: Bearer sensitive\npassword=private";
  const wrapper=mount(OperationNotice,{props:{error,retry}});
  expect(wrapper.text()).not.toMatch(/anonymous|sensitive|private/);
  expect(publicError(error)).toContain("https://example.invalid/path");
  await wrapper.get("button").trigger("click");
  await flushPromises();
  expect(retry).toHaveBeenCalledOnce();
  expect(wrapper.text()).toContain("第二次读取失败");
  wrapper.unmount();
});
