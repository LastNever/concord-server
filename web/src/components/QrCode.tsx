import { useEffect, useState } from 'react';
import QRCode from 'qrcode';

export function QrCode({ value, size = 210 }: { value: string; size?: number }) {
  const [svg, setSvg] = useState<string>('');

  useEffect(() => {
    let active = true;
    QRCode.toString(value, {
      type: 'svg',
      margin: 2,
      width: size,
      color: { dark: '#0f172a', light: '#ffffff' },
    })
      .then((res) => {
        if (active) setSvg(res);
      })
      .catch(() => {
        if (active) setSvg('');
      });
    return () => {
      active = false;
    };
  }, [value, size]);

  if (!svg) {
    return (
      <div
        style={{ width: size, height: size }}
        className="rounded-2xl bg-white flex items-center justify-center text-xs text-slate-400"
      >
        QR
      </div>
    );
  }

  return (
    <div
      className="inline-block rounded-2xl bg-white p-2 shadow-sm border border-slate-200/80"
      style={{ width: size + 16, height: size + 16 }}
      dangerouslySetInnerHTML={{ __html: svg }}
    />
  );
}
