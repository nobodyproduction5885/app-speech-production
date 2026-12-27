import React,{useEffect,useRef} from 'react';
import {Icon} from './Icon';
export function Dialog({title,children,onClose}:{title:string;children:React.ReactNode;onClose:()=>void}){
 const ref=useRef<HTMLDialogElement>(null);
 useEffect(()=>{const el=ref.current;el?.showModal();return ()=>el?.close();},[]);
 return <dialog ref={ref} onCancel={e=>{e.preventDefault();onClose();}} aria-label={title} className="dialog"><header><h2>{title}</h2><button className="icon-button" aria-label="Close dialog" onClick={onClose}><Icon name="close"/></button></header>{children}</dialog>;
}
