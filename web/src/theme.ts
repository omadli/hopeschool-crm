import { darken, DEFAULT_THEME, type MantineColorsTuple } from '@mantine/core';
// Oq yozuv o'qiladigan bo'lishi uchun asosiy tugma rangi (5) to'q olinadi
const deep = (k: string): MantineColorsTuple => { const c = DEFAULT_THEME.colors[k]; return [c[0], c[1], c[2], c[4], c[7], c[9], darken(c[9], 0.14), darken(c[9], 0.28), darken(c[9], 0.42), darken(c[9], 0.56)]; };
export const PALETTES: Record<string, { name: string; colors: MantineColorsTuple }> = {
  blue: { name: "Ko'k", colors: ['#eef4ff', '#d9e6ff', '#b3cdff', '#84acf7', '#5189ec', '#2c6bd4', '#2257b3', '#1c468f', '#18386f', '#122a52'] },
  teal: { name: 'Yashil', colors: deep('teal') }, violet: { name: 'Binafsha', colors: deep('violet') }, pink: { name: 'Olcha', colors: deep('pink') },
};
