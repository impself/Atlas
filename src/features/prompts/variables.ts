/**
 * 解析提示词正文中的 `{{变量名}}` 占位符（去重保序），供「填参复制」表单与高亮提示使用。
 */
const VARIABLE_PATTERN = /\{\{\s*([^{}\n\r]+?)\s*\}\}/g;

export function extractPromptVariables(content: string): string[] {
  const seen = new Set<string>();
  const result: string[] = [];
  for (const match of content.matchAll(VARIABLE_PATTERN)) {
    const name = match[1]?.trim() ?? "";
    if (name !== "" && !seen.has(name)) {
      seen.add(name);
      result.push(name);
    }
  }
  return result;
}

/**
 * 将变量值填入提示词模板；未填写的变量保留原始占位符，方便复制前核对。
 */
export function renderPromptTemplate(
  content: string,
  values: Record<string, string>,
): string {
  return content.replace(VARIABLE_PATTERN, (raw, captured: string) => {
    const name = captured.trim();
    const val = values[name];
    return val !== undefined && val !== "" ? val : raw;
  });
}
