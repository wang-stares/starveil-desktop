export function BrandMark({ size = 28, className = "" }: { size?: number; className?: string }) {
  return <img src="/logo.svg" width={size} height={size} alt="星幕 StarVeil" className={`brand-mark ${className}`} draggable={false} />;
}

export function BrandLockup({ compact = false }: { compact?: boolean }) {
  return (
    <div className={`brand-lockup ${compact ? "is-compact" : ""}`}>
      <BrandMark size={compact ? 26 : 30} />
      {!compact && (
        <>
          <span className="brand-en">StarVeil</span>
          <span className="brand-cn">星幕</span>
        </>
      )}
    </div>
  );
}