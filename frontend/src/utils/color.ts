import { clsx, type ClassValue } from 'clsx';
import { twMerge } from 'tailwind-merge';
import type { ColorCategory } from '../types/api';

export function cn(...inputs: ClassValue[]) {
  return twMerge(clsx(inputs));
}

export const CATEGORY_SWATCH: Record<ColorCategory, string> = {
  red: '#DC2626',
  orange: '#EA580C',
  yellow: '#EAB308',
  green: '#16A34A',
  cyan: '#06B6D4',
  blue: '#2563EB',
  purple: '#9333EA',
  pink: '#EC4899',
  brown: '#92400E',
  black: '#18181B',
  white: '#F4F4F5',
  grey: '#71717A',
};

export const COLOR_NAMED_SWATCHES: { id: string; label: string; hex: string }[] = [
  { id: 'dark_blue', label: 'Dark Blue', hex: '#122A69' },
  { id: 'blue', label: 'Blue', hex: '#236ED2' },
  { id: 'light_blue', label: 'Light Blue', hex: '#91C8F2' },
  { id: 'cyan', label: 'Cyan', hex: '#1EC3CD' },
  { id: 'green', label: 'Green', hex: '#349E4E' },
  { id: 'yellow', label: 'Yellow', hex: '#F0C828' },
  { id: 'orange', label: 'Orange', hex: '#EE7D23' },
  { id: 'red', label: 'Red', hex: '#D72D2D' },
  { id: 'pink', label: 'Pink', hex: '#EB699B' },
  { id: 'purple', label: 'Purple', hex: '#873EC3' },
  { id: 'brown', label: 'Brown', hex: '#845430' },
  { id: 'black', label: 'Black', hex: '#121216' },
  { id: 'grey', label: 'Grey', hex: '#828488' },
  { id: 'white', label: 'White', hex: '#F6F6F4' },
];

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}
