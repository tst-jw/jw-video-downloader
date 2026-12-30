package org.jwvd.portability.qa;
import android.content.ContentResolver;
import android.net.Uri;
import java.io.*;
import java.security.*;
final class VerifiedCopy {
 static void copy(ContentResolver resolver,Uri source,Uri dest,long expectedSize,String expectedMd5,CatalogClient.Cancel cancel) throws Exception {
  if(source.equals(dest)||!expectedMd5.matches("[a-fA-F0-9]{32}"))throw new IOException("Copie non vérifiable");
  MessageDigest md=MessageDigest.getInstance("MD5");long count=0;
  try(InputStream in=resolver.openInputStream(source);OutputStream out=resolver.openOutputStream(dest,"w")){
   if(in==null||out==null)throw new IOException("Flux indisponible");byte[] buf=new byte[65536];int n;
   while((n=in.read(buf))!=-1){if(cancel.cancelled())throw new InterruptedIOException("Arrêt");md.update(buf,0,n);out.write(buf,0,n);count+=n;}
  }
  if((expectedSize>0&&count!=expectedSize)||!CatalogClient.hex(md.digest()).equalsIgnoreCase(expectedMd5))throw new IOException("Source modifiée depuis l’analyse");
  md.reset();long readback=0;
  try(InputStream in=resolver.openInputStream(dest)){if(in==null)throw new IOException("Relecture impossible");byte[] buf=new byte[65536];int n;while((n=in.read(buf))!=-1){if(cancel.cancelled())throw new InterruptedIOException("Arrêt");md.update(buf,0,n);readback+=n;}}
  if(readback!=count||!CatalogClient.hex(md.digest()).equalsIgnoreCase(expectedMd5))throw new IOException("Copie non conforme");
 }
}
