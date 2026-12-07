import { useEffect, type MutableRefObject } from "react";
import { useNavigate, type NavigateFunction } from "react-router-dom";

export function RouterNavigateBridge({
  navigateRef,
}: {
  navigateRef: MutableRefObject<NavigateFunction | null>;
}) {
  const navigate = useNavigate();
  useEffect(() => {
    navigateRef.current = navigate;
    return () => {
      navigateRef.current = null;
    };
  }, [navigate, navigateRef]);
  return null;
}
